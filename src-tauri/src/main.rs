#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use rusqlite::{params, Connection};
use rust_xlsxwriter::{Format, Workbook};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::Manager;

#[derive(Clone)]
struct AppState {
  db_path: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
struct WorkLog {
  id: i64,
  work_date: String,
  content: String,
}

#[derive(Debug, Deserialize)]
struct WorkLogPayload {
  id: Option<i64>,
  work_date: String,
  content: String,
}

fn to_err<E: std::fmt::Display>(e: E) -> String {
  e.to_string()
}

fn with_conn<F, T>(state: &AppState, f: F) -> Result<T, String>
where
  F: FnOnce(&Connection) -> Result<T, String>,
{
  let conn = Connection::open(&state.db_path).map_err(to_err)?;
  f(&conn)
}

fn init_db(db_path: &Path) -> Result<(), String> {
  let conn = Connection::open(db_path).map_err(to_err)?;
  conn
    .execute_batch(
      r#"
      CREATE TABLE IF NOT EXISTS work_logs (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        work_date TEXT NOT NULL,
        content TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT (datetime('now')),
        updated_at TEXT NOT NULL DEFAULT (datetime('now'))
      );
      CREATE INDEX IF NOT EXISTS idx_work_logs_date ON work_logs(work_date);
      "#,
    )
    .map_err(to_err)?;
  Ok(())
}

#[tauri::command]
fn list_logs(date: String, state: tauri::State<AppState>) -> Result<Vec<WorkLog>, String> {
  with_conn(&state, |conn| {
    let mut stmt = conn
      .prepare(
        "SELECT id, work_date, content
         FROM work_logs
         WHERE work_date = ?1
         ORDER BY id ASC",
      )
      .map_err(to_err)?;

    let rows = stmt
      .query_map([date], |row| {
        Ok(WorkLog {
          id: row.get(0)?,
          work_date: row.get(1)?,
          content: row.get(2)?,
        })
      })
      .map_err(to_err)?;

    let logs: Result<Vec<WorkLog>, _> = rows.collect();
    logs.map_err(to_err)
  })
}

#[tauri::command]
fn create_log(payload: WorkLogPayload, state: tauri::State<AppState>) -> Result<i64, String> {
  with_conn(&state, |conn| {
    conn
      .execute(
        "INSERT INTO work_logs(work_date, content, updated_at)
         VALUES (?1, ?2, datetime('now'))",
        params![payload.work_date, payload.content],
      )
      .map_err(to_err)?;
    Ok(conn.last_insert_rowid())
  })
}

#[tauri::command]
fn update_log(payload: WorkLogPayload, state: tauri::State<AppState>) -> Result<(), String> {
  let id = payload.id.ok_or_else(|| "鏇存柊缂哄皯 id".to_string())?;
  with_conn(&state, |conn| {
    conn
      .execute(
        "UPDATE work_logs
         SET work_date = ?1, content = ?2, updated_at = datetime('now')
         WHERE id = ?3",
        params![payload.work_date, payload.content, id],
      )
      .map_err(to_err)?;
    Ok(())
  })
}

#[tauri::command]
fn delete_log(id: i64, state: tauri::State<AppState>) -> Result<(), String> {
  with_conn(&state, |conn| {
    conn
      .execute("DELETE FROM work_logs WHERE id = ?1", [id])
      .map_err(to_err)?;
    Ok(())
  })
}

#[tauri::command]
fn generate_supplement(date: String, state: tauri::State<AppState>) -> Result<String, String> {
  let logs = list_logs(date.clone(), state)?;
  let tag = date.replace('-', "");
  if logs.is_empty() {
    return Ok(format!("【今日任务{}】\n1.（暂无记录）", tag));
  }

  let mut lines = Vec::with_capacity(logs.len() + 1);
  lines.push(format!("【今日任务{}】", tag));
  for (idx, log) in logs.iter().enumerate() {
    lines.push(format!("{}.{}", idx + 1, log.content));
  }
  Ok(lines.join("\n"))
}

#[tauri::command]
fn export_logs_excel(
  start_date: String,
  end_date: String,
  file_path: String,
  state: tauri::State<AppState>,
) -> Result<String, String> {
  with_conn(&state, |conn| {
    let mut stmt = conn
      .prepare(
        "SELECT work_date, content
         FROM work_logs
         WHERE work_date >= ?1 AND work_date <= ?2
         ORDER BY work_date ASC, id ASC",
      )
      .map_err(to_err)?;

    let rows = stmt
      .query_map(params![start_date, end_date], |row| {
        let date: String = row.get(0)?;
        let content: String = row.get(1)?;
        Ok((date, content))
      })
      .map_err(to_err)?;

    let items: Result<Vec<(String, String)>, _> = rows.collect();
    let items = items.map_err(to_err)?;

    // 按日期分组，同日多条合并为 1.xxx\n2.xxx
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
    for (date, content) in items {
      if let Some(last) = grouped.last_mut() {
        if last.0 == date {
          last.1.push(content);
          continue;
        }
      }
      grouped.push((date, vec![content]));
    }

    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    let wrap_fmt = Format::new().set_text_wrap();

    // 列宽：日期列 12，内容列 60
    worksheet.set_column_width(0, 12).map_err(to_err)?;
    worksheet.set_column_width(1, 60).map_err(to_err)?;

    worksheet.write_string(0, 0, "日期").map_err(to_err)?;
    worksheet.write_string(0, 1, "内容").map_err(to_err)?;

    for (index, (date, contents)) in grouped.iter().enumerate() {
      let row = (index + 1) as u32;
      let combined = contents.join("\n");
      // 行高：按实际折行数估算（中文字符宽度=2，列宽60，每行15pt）
      let total_lines: f64 = contents
        .iter()
        .map(|c| {
          let content_units: f64 = c
            .chars()
            .map(|ch| if ch > '\u{00FF}' { 2.0_f64 } else { 1.0_f64 })
            .sum();
          (content_units / 58.0_f64).ceil().max(1.0)
        })
        .sum::<f64>();
      worksheet.set_row_height(row, total_lines * 15.0 + 4.0).map_err(to_err)?;
      worksheet.write_string(row, 0, date).map_err(to_err)?;
      worksheet
        .write_string_with_format(row, 1, &combined, &wrap_fmt)
        .map_err(to_err)?;
    }

    workbook.save(&file_path).map_err(to_err)?;
    Ok(file_path)
  })
}

fn main() {
  tauri::Builder::default()
    .setup(|app| {
      let app_data_dir = app.path().app_data_dir().map_err(to_err)?;
      fs::create_dir_all(&app_data_dir).map_err(to_err)?;
      let db_path = app_data_dir.join("work_logs.db");
      init_db(&db_path)?;
      app.manage(AppState { db_path });
      Ok(())
    })
    .invoke_handler(tauri::generate_handler![
      list_logs,
      create_log,
      update_log,
      delete_log,
      generate_supplement,
      export_logs_excel
    ])
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}
