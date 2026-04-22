import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { desktopDir, join } from "@tauri-apps/api/path";
import dayjs from "dayjs";
import {
  Button,
  Card,
  DatePicker,
  Form,
  Input,
  message,
  Popconfirm,
  Space,
  Table
} from "antd";

const today = new Date().toISOString().slice(0, 10);
const { RangePicker } = DatePicker;

function App() {
  const [messageApi, contextHolder] = message.useMessage();
  const [form] = Form.useForm();
  const [editingId, setEditingId] = useState(null);
  const [queryDate, setQueryDate] = useState(today);
  const [exportRange, setExportRange] = useState([
    dayjs(today.slice(0, 8) + "01"),
    dayjs(today)
  ]);
  const [logs, setLogs] = useState([]);
  const [selectedRowKeys, setSelectedRowKeys] = useState([]);

  const refresh = useCallback(async (date) => {
    const targetDate = date || queryDate;
    const rows = await invoke("list_logs", { date: targetDate });
    setLogs(rows);
    if (rows.length > 0) {
      const latestId = rows[rows.length - 1].id;
      setSelectedRowKeys([latestId]);
    } else {
      setSelectedRowKeys([]);
    }
  }, [queryDate]);

  const onSave = async () => {
    try {
      const values = await form.validateFields();
      const payload = {
        work_date: values.workDate.format("YYYY-MM-DD"),
        content: values.content.trim()
      };

      if (editingId) {
        await invoke("update_log", {
          payload: { ...payload, id: Number(editingId) }
        });
        messageApi.success("更新成功");
      } else {
        await invoke("create_log", { payload });
        messageApi.success("新增成功");
      }

      form.resetFields();
      form.setFieldValue("workDate", dayjs(payload.work_date));
      setEditingId(null);
      setQueryDate(payload.work_date);
      await refresh(payload.work_date);

    } catch (error) {
      messageApi.error(String(error));
    }
  };

  const onEdit = (item) => {
    setEditingId(item.id);
    form.setFieldsValue({
      workDate: dayjs(item.work_date),
      content: item.content
    });
  };

  const onDelete = async (id) => {
    try {
      await invoke("delete_log", { id });
      messageApi.success("删除成功");
      await refresh();
    } catch (error) {
      messageApi.error(String(error));
    }
  };

  const onExport = async () => {
    try {
      if (!exportRange || exportRange.length !== 2) {
        messageApi.warning("请先选择开始和结束日期");
        return;
      }
      const startDate = exportRange[0].format("YYYY-MM-DD");
      const endDate = exportRange[1].format("YYYY-MM-DD");

      const dateTag = `${startDate.replaceAll("-", "")}-${endDate.replaceAll("-", "")}`;
      const desktop = await desktopDir();
      const filePath = await join(desktop, `工作日志_${dateTag}.xlsx`);
      const exported = await invoke("export_logs_excel", {
        startDate,
        endDate,
        filePath
      });
      messageApi.success(`导出成功：${exported}`);
    } catch (error) {
      messageApi.error(String(error));
    }
  };

  const supplementTitle = useMemo(() => {
    if (!queryDate) return "";
    return `【今日任务${queryDate.replaceAll("-", "")}】`;
  }, [queryDate]);

  const selectedLogs = useMemo(() => {
    if (!selectedRowKeys.length) return [];
    const keySet = new Set(selectedRowKeys);
    return logs.filter((item) => keySet.has(item.id));
  }, [logs, selectedRowKeys]);

  const previewText = useMemo(() => {
    if (!selectedLogs.length) {
      return `${supplementTitle}\n（请先点击日志列表中的一条数据）`;
    }
    const lines = selectedLogs
      .slice()
      .sort((a, b) => a.id - b.id)
      .map((item) => item.content);
    return `${supplementTitle}\n${lines.join("\n")}`;
  }, [selectedLogs, supplementTitle]);

  const onCopySupplement = async () => {
    try {
      await navigator.clipboard.writeText(previewText);
      messageApi.success("已复制补充信息");
    } catch (error) {
      messageApi.error(`复制失败：${String(error)}`);
    }
  };

  useEffect(() => {
    refresh(queryDate).catch((error) => messageApi.error(String(error)));
  }, [queryDate, refresh, messageApi]);

  useEffect(() => {
    form.setFieldsValue({
      workDate: dayjs(today)
    });
  }, [form]);

  const columns = [
    { title: "ID", dataIndex: "id", width: 80 },
    { title: "日期", dataIndex: "work_date", width: 130 },
    { title: "工作内容", dataIndex: "content" },
    {
      title: "操作",
      width: 150,
      render: (_, record) => (
        <Space>
          <Button size="small" onClick={() => onEdit(record)}>编辑</Button>
          <Popconfirm title="确认删除？" onConfirm={() => onDelete(record.id)}>
            <Button size="small" danger>删除</Button>
          </Popconfirm>
        </Space>
      )
    }
  ];

  return (
    <>
      {contextHolder}
      <main className="container">
        <h1>工作日志</h1>

        <Card title="新增 / 编辑" className="panel">
          <Form
            layout="vertical"
            form={form}
            onFinish={onSave}
            initialValues={{ workDate: dayjs(today), content: "" }}
          >
            <div className="grid">
              <Form.Item className="field" name="workDate" label="日期" rules={[{ required: true }]}>
                <DatePicker style={{ width: "100%" }} />
              </Form.Item>
              <Form.Item className="field full" name="content" label="工作内容" rules={[{ required: true }]}>
                <Input.TextArea rows={3} />
              </Form.Item>
            </div>
            <Space style={{ marginTop: 16 }}>
              <Button type="primary" htmlType="submit">{editingId ? "更新" : "保存"}</Button>
              <Button
                onClick={() => {
                  setEditingId(null);
                  form.resetFields();
                  form.setFieldsValue({ workDate: dayjs(queryDate) });
                }}
              >
                清空
              </Button>
            </Space>
          </Form>
        </Card>

        <Card title="查询与导出" className="panel">
          <Space wrap>
            <DatePicker value={dayjs(queryDate)} onChange={(d) => d && setQueryDate(d.format("YYYY-MM-DD"))} />
            <Button onClick={() => refresh(queryDate)}>按日期查询</Button>
            <RangePicker value={exportRange} onChange={(dates) => setExportRange(dates || [])} />
            <Button type="primary" onClick={onExport}>按范围导出 Excel</Button>
          </Space>
          <p className="tips">导出结构为两列：日期、内容。</p>
        </Card>

        <Card title="日志列表" className="panel">
          <Table
            rowKey="id"
            dataSource={logs}
            columns={columns}
            rowSelection={{
              selectedRowKeys,
              onChange: (keys) => setSelectedRowKeys(keys)
            }}
            onRow={(record) => ({
              onClick: () => setSelectedRowKeys([record.id])
            })}
            pagination={{ pageSize: 8 }}
            scroll={{ x: 980 }}
          />
        </Card>

        <Card
          title="补充信息预览"
          className="panel"
          extra={<Button onClick={onCopySupplement}>复制</Button>}
        >
          <pre>{previewText}</pre>
        </Card>
      </main>
    </>
  );
}

export default App;
