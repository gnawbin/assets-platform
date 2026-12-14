"use client";

/**
 * MCP 服务列表（P1）
 *
 * - 手动注册 / 编辑（远程 streamable_http）
 * - 测试连接（不可达返回 ok=false，不弹异常）
 * - 发现工具（tools/list 回写 `mcp_tool`）
 * - 删除（软删）
 *
 * 详情页：`/mcp/{id}`（工具清单 / 执行 / 变量在后续阶段补齐）。
 */

import React, { useCallback, useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import Layout from "@/components/Layout";
import {
  ActionIcon,
  Alert,
  Badge,
  Button,
  Group,
  Loader,
  Modal,
  Paper,
  Select,
  Stack,
  Table,
  Text,
  TextInput,
  Textarea,
  Title,
  Tooltip,
} from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import { modals } from "@mantine/modals";
import {
  IconAlertCircle,
  IconEdit,
  IconPlugConnected,
  IconPlus,
  IconRefresh,
  IconSearch,
  IconTrash,
  IconWand,
} from "@tabler/icons-react";
import { notifyError, notifySuccess } from "@/utils/notify";
import {
  MCP_STATUS_COLOR,
  MCP_STATUS_LABEL,
  MCP_TRANSPORT_LABEL,
  createMcpService,
  deleteMcpService,
  discoverMcpTools,
  generateMcpService,
  listMcpServices,
  testMcpService,
  updateMcpService,
  type McpServiceInput,
  type McpServiceView,
  type McpTransport,
} from "@/services/mcpService";

const TRANSPORT_OPTIONS = [
  { value: "streamable_http", label: "Streamable HTTP" },
  { value: "sse", label: "SSE（P2 支持）" },
  { value: "stdio", label: "stdio（本机，P2 支持）" },
];

const MODE_OPTIONS = [
  { value: "remote", label: "远程端点" },
  { value: "local", label: "本机进程（P2 支持）" },
];

interface FormState {
  name: string;
  displayName: string;
  description: string;
  transport: McpTransport;
  connectionMode: "remote" | "local";
  endpointUrl: string;
  headersText: string;
}

const EMPTY_FORM: FormState = {
  name: "",
  displayName: "",
  description: "",
  transport: "streamable_http",
  connectionMode: "remote",
  endpointUrl: "",
  headersText: "",
};

/** 解析 `Name: Value` 每行一条的认证头 */
function parseHeaders(text: string): { name: string; value: string }[] | null {
  const headers: { name: string; value: string }[] = [];
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line) continue;
    const index = line.indexOf(":");
    if (index <= 0) return null;
    headers.push({
      name: line.slice(0, index).trim(),
      value: line.slice(index + 1).trim(),
    });
  }
  return headers;
}

function formatTime(value: string | null): string {
  if (!value) return "-";
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? "-" : date.toLocaleString();
}

export default function McpServicesPage() {
  const router = useRouter();
  const [services, setServices] = useState<McpServiceView[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [form, setForm] = useState<FormState>(EMPTY_FORM);
  const [opened, { open, close }] = useDisclosure(false);
  const [genOpened, { open: openGen, close: closeGen }] = useDisclosure(false);
  const [genForm, setGenForm] = useState({
    serviceName: "",
    displayName: "",
    port: "8100",
    requirement: "",
    model: "",
  });
  const [generating, setGenerating] = useState(false);

  const load = useCallback(async () => {
    try {
      setError(null);
      setServices(await listMcpServices());
    } catch (err) {
      setError(err instanceof Error ? err.message : "加载 MCP 服务失败");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const openCreate = () => {
    setEditingId(null);
    setForm(EMPTY_FORM);
    open();
  };

  const openEdit = (service: McpServiceView) => {
    setEditingId(service.id);
    setForm({
      name: service.name,
      displayName: service.display_name ?? "",
      description: service.description ?? "",
      transport: (service.transport as McpTransport) ?? "streamable_http",
      connectionMode: service.connection_mode === "local" ? "local" : "remote",
      endpointUrl: service.endpoint_url ?? "",
      headersText: "",
    });
    open();
  };

  const submit = async () => {
    const headers = form.headersText.trim()
      ? parseHeaders(form.headersText)
      : null;
    if (form.headersText.trim() && headers === null) {
      notifyError("认证头格式错误", "每行使用「Name: Value」格式");
      return;
    }
    const input: McpServiceInput = {
      name: form.name.trim(),
      display_name: form.displayName.trim() || null,
      description: form.description.trim() || null,
      transport: form.transport,
      connection_mode: form.connectionMode,
      endpoint_url: form.endpointUrl.trim() || null,
      // 留空 = 沿用已保存的认证头（更新场景）
      headers,
    };
    setSaving(true);
    try {
      if (editingId) {
        await updateMcpService(editingId, input);
        notifySuccess("已更新", `MCP 服务 ${input.name} 已保存`);
      } else {
        await createMcpService(input);
        notifySuccess(
          "已注册",
          `MCP 服务 ${input.name} 已创建，可点击「测试」验证连通性`,
        );
      }
      close();
      await load();
    } catch (err) {
      notifyError(
        "保存失败",
        err instanceof Error ? err.message : "请检查参数",
      );
    } finally {
      setSaving(false);
    }
  };

  const submitGenerate = async () => {
    if (!genForm.serviceName.trim() || !genForm.requirement.trim()) {
      notifyError("参数缺失", "服务名与业务需求必填");
      return;
    }
    setGenerating(true);
    try {
      const port = Number.parseInt(genForm.port, 10);
      await generateMcpService({
        serviceName: genForm.serviceName.trim(),
        displayName: genForm.displayName.trim() || null,
        port: Number.isFinite(port) && port > 0 ? port : 0,
        requirement: genForm.requirement.trim(),
        model: genForm.model.trim() || null,
      });
      notifySuccess("已入队", "生成任务已提交，正在跳转队列页");
      closeGen();
      router.push("/mcp/queue");
      await load();
    } catch (err) {
      notifyError(
        "提交失败",
        err instanceof Error ? err.message : "请检查参数",
      );
    } finally {
      setGenerating(false);
    }
  };

  const test = async (service: McpServiceView) => {
    try {
      const health = await testMcpService(service.id);
      if (health.ok) {
        notifySuccess(
          "连接成功",
          `${health.tool_count} 个工具 · ${health.latency_ms}ms`,
        );
      } else {
        notifyError("连接失败", health.error ?? "端点不可达");
      }
      await load();
    } catch (err) {
      notifyError(
        "测试失败",
        err instanceof Error ? err.message : "请检查配置",
      );
    }
  };

  const discover = async (service: McpServiceView) => {
    try {
      const tools = await discoverMcpTools(service.id);
      notifySuccess("发现完成", `已同步 ${tools.length} 个工具`);
      await load();
    } catch (err) {
      notifyError(
        "发现失败",
        err instanceof Error ? err.message : "请先确认连通性",
      );
    }
  };

  const remove = (service: McpServiceView) => {
    modals.openConfirmModal({
      title: "删除 MCP 服务",
      children: (
        <Text size="sm">
          确认删除「{service.name}」？删除后其工具将不再对 Agent 提供（软删）。
        </Text>
      ),
      labels: { confirm: "删除", cancel: "取消" },
      confirmProps: { color: "red" },
      onConfirm: async () => {
        try {
          await deleteMcpService(service.id);
          notifySuccess("已删除", service.name);
          await load();
        } catch (err) {
          notifyError(
            "删除失败",
            err instanceof Error ? err.message : "请稍后重试",
          );
        }
      },
    });
  };

  return (
    <Layout>
      <Group justify="space-between" mb="md">
        <div>
          <Title order={3}>MCP 服务</Title>
          <Text size="xs" c="dimmed">
            把 MCP 当作资产治理：注册 → 测试 → 发现工具 → 执行（P1 支持远程
            streamable_http）
          </Text>
        </div>
        <Group gap="sm">
          <Tooltip label="刷新">
            <ActionIcon
              variant="light"
              onClick={() => void load()}
              loading={loading}
            >
              <IconRefresh size={16} />
            </ActionIcon>
          </Tooltip>
          <Button
            variant="light"
            leftSection={<IconWand size={16} />}
            onClick={openGen}
          >
            生成 MCP
          </Button>
          <Button leftSection={<IconPlus size={16} />} onClick={openCreate}>
            新增 MCP
          </Button>
        </Group>
      </Group>

      {error && (
        <Alert
          icon={<IconAlertCircle size={16} />}
          color="red"
          mb="md"
          title="加载失败"
        >
          {error}
        </Alert>
      )}

      <Paper withBorder>
        {loading && services.length === 0 ? (
          <Group justify="center" py="xl">
            <Loader size="sm" />
          </Group>
        ) : services.length === 0 ? (
          <Text c="dimmed" size="sm" ta="center" py="xl">
            暂无 MCP 服务。点击右上角「新增 MCP」注册一个远程 streamable_http
            端点。
          </Text>
        ) : (
          <Table striped highlightOnHover verticalSpacing="xs">
            <Table.Thead>
              <Table.Tr>
                <Table.Th>服务</Table.Th>
                <Table.Th w={90}>状态</Table.Th>
                <Table.Th w={140}>传输</Table.Th>
                <Table.Th>端点</Table.Th>
                <Table.Th w={70}>工具</Table.Th>
                <Table.Th w={170}>更新时间</Table.Th>
                <Table.Th w={190} />
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {" "}
              {services.map((service) => (
                <Table.Tr key={service.id}>
                  <Table.Td>
                    <Text fw={500}>{service.display_name || service.name}</Text>
                    <Text size="xs" c="dimmed">
                      {service.name}
                    </Text>
                    {service.last_error && (
                      <Text size="xs" c="red" lineClamp={1}>
                        {service.last_error}
                      </Text>
                    )}
                  </Table.Td>
                  <Table.Td>
                    <Badge
                      color={MCP_STATUS_COLOR[service.status] ?? "gray"}
                      variant="light"
                    >
                      {MCP_STATUS_LABEL[service.status] ?? service.status}
                    </Badge>
                  </Table.Td>
                  <Table.Td>
                    <Text size="sm">
                      {MCP_TRANSPORT_LABEL[service.transport] ??
                        service.transport}
                    </Text>
                    <Text size="xs" c="dimmed">
                      {service.connection_mode === "local" ? "本机" : "远程"}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    <Text size="sm" lineClamp={1}>
                      {service.endpoint_url ?? "-"}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    <Badge variant="light">{service.tool_count}</Badge>
                  </Table.Td>
                  <Table.Td>
                    <Text size="xs" c="dimmed">
                      {formatTime(service.updated_at)}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    <Group gap={4} justify="flex-end">
                      <Tooltip label="详情 / 工具">
                        <ActionIcon
                          variant="subtle"
                          onClick={() =>
                            router.push(`/mcp/detail?serviceId=${service.id}`)
                          }
                        >
                          <IconSearch size={16} />
                        </ActionIcon>
                      </Tooltip>
                      <Tooltip label="测试连接">
                        <ActionIcon
                          variant="subtle"
                          onClick={() => void test(service)}
                        >
                          <IconPlugConnected size={16} />
                        </ActionIcon>
                      </Tooltip>
                      <Tooltip label="发现工具">
                        <ActionIcon
                          variant="subtle"
                          onClick={() => void discover(service)}
                        >
                          <IconRefresh size={16} />
                        </ActionIcon>
                      </Tooltip>
                      <Tooltip label="编辑">
                        <ActionIcon
                          variant="subtle"
                          onClick={() => openEdit(service)}
                        >
                          <IconEdit size={16} />
                        </ActionIcon>
                      </Tooltip>
                      <Tooltip label="删除">
                        <ActionIcon
                          variant="subtle"
                          color="red"
                          onClick={() => remove(service)}
                        >
                          <IconTrash size={16} />
                        </ActionIcon>
                      </Tooltip>
                    </Group>
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        )}
      </Paper>
      <Modal
        opened={opened}
        onClose={close}
        title={editingId ? "编辑 MCP 服务" : "新增 MCP 服务"}
        size="lg"
      >
        <Stack gap="sm">
          <TextInput
            label="服务名"
            required
            description="租户内唯一；只允许字母、数字、-、_、."
            value={form.name}
            onChange={(event) =>
              setForm({ ...form, name: event.currentTarget.value })
            }
          />
          <TextInput
            label="展示名"
            value={form.displayName}
            onChange={(event) =>
              setForm({ ...form, displayName: event.currentTarget.value })
            }
          />
          <Textarea
            label="说明"
            minRows={2}
            value={form.description}
            onChange={(event) =>
              setForm({ ...form, description: event.currentTarget.value })
            }
          />
          <Group grow>
            <Select
              label="传输方式"
              data={TRANSPORT_OPTIONS}
              value={form.transport}
              allowDeselect={false}
              onChange={(value) =>
                setForm({
                  ...form,
                  transport: (value as McpTransport) ?? "streamable_http",
                })
              }
            />
            <Select
              label="连接模式"
              data={MODE_OPTIONS}
              value={form.connectionMode}
              allowDeselect={false}
              onChange={(value) =>
                setForm({
                  ...form,
                  connectionMode: value === "local" ? "local" : "remote",
                })
              }
            />
          </Group>
          <TextInput
            label="端点"
            placeholder="http://127.0.0.1:8100/mcp"
            description="远程 MCP 必填；本机进程模式留空"
            value={form.endpointUrl}
            onChange={(event) =>
              setForm({ ...form, endpointUrl: event.currentTarget.value })
            }
          />
          <Textarea
            label="认证头"
            placeholder="Authorization: Bearer ***"
            minRows={3}
            description={
              editingId
                ? "每行一条 Name: Value；留空 = 沿用已保存的认证头"
                : "每行一条 Name: Value；落库前 AES-GCM 加密"
            }
            value={form.headersText}
            onChange={(event) =>
              setForm({ ...form, headersText: event.currentTarget.value })
            }
          />
          <Group justify="flex-end">
            <Button variant="default" onClick={close}>
              取消
            </Button>
            <Button loading={saving} onClick={() => void submit()}>
              保存
            </Button>
          </Group>
        </Stack>
      </Modal>

      <Modal
        opened={genOpened}
        onClose={closeGen}
        title="生成 MCP（固定规范 + 三道校验）"
        size="lg"
      >
        <Stack gap="sm">
          <Alert color="blue" variant="light">
            生成任务会进入队列：调模型 → 结构/依赖校验（失败修复一次）→ OSS 归档
            → （MCP_RUNTIME_MODE=local 时）启动。规范由后端硬编码，不需要填写。
          </Alert>
          <TextInput
            label="服务名"
            required
            description="租户内唯一；只允许字母、数字、-、_、."
            value={genForm.serviceName}
            onChange={(event) =>
              setGenForm({ ...genForm, serviceName: event.currentTarget.value })
            }
          />
          <TextInput
            label="展示名"
            value={genForm.displayName}
            onChange={(event) =>
              setGenForm({ ...genForm, displayName: event.currentTarget.value })
            }
          />
          <TextInput
            label="本机端口"
            description="0 = 自动从 MCP_PORT_RANGE 分配"
            value={genForm.port}
            onChange={(event) =>
              setGenForm({ ...genForm, port: event.currentTarget.value })
            }
          />
          <Textarea
            label="业务需求"
            required
            minRows={5}
            autosize
            placeholder="例如：查询 Tower 作业状态；工具 get_job(job_id)；连接参数从环境变量读取…"
            value={genForm.requirement}
            onChange={(event) =>
              setGenForm({ ...genForm, requirement: event.currentTarget.value })
            }
          />
          <TextInput
            label="指定模型（可选）"
            placeholder="留空使用默认 chat 模型；可填 llm_model.model_code"
            value={genForm.model}
            onChange={(event) =>
              setGenForm({ ...genForm, model: event.currentTarget.value })
            }
          />
          <Group justify="flex-end">
            <Button variant="default" onClick={closeGen}>
              取消
            </Button>
            <Button
              leftSection={<IconWand size={16} />}
              loading={generating}
              onClick={() => void submitGenerate()}
            >
              提交生成
            </Button>
          </Group>
        </Stack>
      </Modal>
    </Layout>
  );
}
