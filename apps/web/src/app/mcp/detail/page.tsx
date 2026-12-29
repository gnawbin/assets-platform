"use client";

/**
 * MCP 服务详情（P1）
 *
 * 路由：`/mcp/detail?serviceId=xxx`
 *
 * 为什么用 query 而不是 `/mcp/{id}`：桌面端使用静态导出（`output: "export"`），
 * 无法为运行时雪花 ID 预生成动态路由；工作流编辑器同样是「静态路由 + query」。
 *
 * 功能：服务概览 / 工具清单 + Schema 动态表单执行 / 服务变量（掩码编辑）。
 */

import React, { Suspense, useCallback, useEffect, useState } from "react";
import { useRouter, useSearchParams } from "next/navigation";
import Layout from "@/components/Layout";
import {
  ActionIcon,
  Alert,
  Badge,
  Button,
  Center,
  Checkbox,
  Code,
  Group,
  Loader,
  Modal,
  Paper,
  Stack,
  Switch,
  Table,
  Text,
  Textarea,
  TextInput,
  Title,
  Tooltip,
} from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import { modals } from "@mantine/modals";
import {
  IconAlertCircle,
  IconArrowLeft,
  IconHistory,
  IconPlayerPlay,
  IconPlayerStop,
  IconPlus,
  IconRefresh,
  IconTrash,
  IconUpload,
} from "@tabler/icons-react";
import { notifyError, notifySuccess } from "@/utils/notify";
import SchemaForm from "@/components/MCP/SchemaForm";
import {
  MCP_STATUS_COLOR,
  MCP_STATUS_LABEL,
  MCP_TRANSPORT_LABEL,
  createMcpVersion,
  deleteMcpVersion,
  discoverMcpTools,
  executeMcpTool,
  getMcpService,
  getMcpServiceLogs,
  listMcpTools,
  listMcpVars,
  listMcpVersions,
  rollbackMcpVersion,
  saveMcpVars,
  startMcpService,
  stopMcpService,
  testMcpService,
  type McpLogsView,
  type McpServiceView,
  type McpToolCallView,
  type McpToolView,
  type McpVarView,
  type McpVersionView,
} from "@/services/mcpService";

/** 标准三文件（归档弹窗固定这三个路径） */
const VERSION_FILE_PATHS = ["pyproject.toml", "main.py", "README.md"] as const;

interface VarRow {
  key: string;
  value: string;
  is_secret: boolean;
}

function errorText(err: unknown, fallback: string): string {
  return err instanceof Error ? err.message : fallback;
}

function McpDetailInner() {
  const router = useRouter();
  const searchParams = useSearchParams();
  const serviceId = searchParams.get("serviceId") || "";

  const [service, setService] = useState<McpServiceView | null>(null);
  const [tools, setTools] = useState<McpToolView[]>([]);
  const [vars, setVars] = useState<McpVarView[]>([]);
  const [varRows, setVarRows] = useState<VarRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [savingVars, setSavingVars] = useState(false);
  const [versions, setVersions] = useState<McpVersionView[]>([]);
  const [logs, setLogs] = useState<McpLogsView | null>(null);
  const [busy, setBusy] = useState(false);
  const [versionOpened, { open: openVersion, close: closeVersion }] =
    useDisclosure(false);
  const [versionChangeNote, setVersionChangeNote] = useState("");
  const [versionFiles, setVersionFiles] = useState<Record<string, string>>({
    "pyproject.toml": "",
    "main.py": "",
    "README.md": "",
  });
  const [creatingVersion, setCreatingVersion] = useState(false);

  const [execTool, setExecTool] = useState<McpToolView | null>(null);
  const [execValues, setExecValues] = useState<Record<string, unknown>>({});
  const [execConfirm, setExecConfirm] = useState(false);
  const [executing, setExecuting] = useState(false);
  const [execResult, setExecResult] = useState<McpToolCallView | null>(null);
  const [execOpened, { open: openExec, close: closeExec }] =
    useDisclosure(false);

  const applyVars = useCallback((list: McpVarView[]) => {
    setVars(list);
    setVarRows(
      list.map((item) => ({
        key: item.key,
        value: "******",
        is_secret: item.is_secret,
      })),
    );
  }, []);

  const refreshLogs = useCallback(async (id: string) => {
    try {
      setLogs(await getMcpServiceLogs(id));
    } catch {
      setLogs(null);
    }
  }, []);

  const load = useCallback(async () => {
    if (!serviceId) {
      setError("缺少 serviceId 参数");
      setLoading(false);
      return;
    }
    try {
      setError(null);
      const [detail, toolList, varList, versionList] = await Promise.all([
        getMcpService(serviceId),
        listMcpTools(serviceId),
        listMcpVars(serviceId),
        listMcpVersions(serviceId),
      ]);
      setService(detail);
      setTools(toolList);
      setVersions(versionList);
      applyVars(varList);
      void refreshLogs(serviceId);
    } catch (err) {
      setError(errorText(err, "加载 MCP 服务失败"));
    } finally {
      setLoading(false);
    }
  }, [serviceId, applyVars, refreshLogs]);

  useEffect(() => {
    void load();
  }, [load]);

  const test = async () => {
    if (!service) return;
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
      notifyError("测试失败", errorText(err, "请检查配置"));
    }
  };

  const discover = async () => {
    if (!service) return;
    try {
      const list = await discoverMcpTools(service.id);
      setTools(list);
      notifySuccess("发现完成", `已同步 ${list.length} 个工具`);
      await load();
    } catch (err) {
      notifyError("发现失败", errorText(err, "请先确认连通性"));
    }
  };

  const openExecute = (tool: McpToolView) => {
    setExecTool(tool);
    setExecValues({});
    setExecConfirm(false);
    setExecResult(null);
    openExec();
  };

  const submitExecute = async () => {
    if (!service || !execTool) return;
    const needsConfirm = !execTool.read_only || execTool.requires_confirm;
    if (needsConfirm && !execConfirm) {
      notifyError("需要二次确认", "该工具会修改远端状态，请勾选确认后执行");
      return;
    }
    setExecuting(true);
    try {
      const result = await executeMcpTool({
        serviceId: service.id,
        toolName: execTool.name,
        arguments: execValues,
        confirm: execConfirm,
      });
      setExecResult(result);
      if (result.status === "success") {
        notifySuccess("执行成功", `${execTool.name} · ${result.duration_ms}ms`);
      } else {
        notifyError("执行失败", result.error ?? "工具返回错误");
      }
    } catch (err) {
      notifyError("执行失败", errorText(err, "请检查参数或连通性"));
    } finally {
      setExecuting(false);
    }
  };

  const updateVarRow = (index: number, patch: Partial<VarRow>) => {
    setVarRows((rows) =>
      rows.map((row, i) => (i === index ? { ...row, ...patch } : row)),
    );
  };

  const addVarRow = () => {
    setVarRows((rows) => [...rows, { key: "", value: "", is_secret: true }]);
  };

  const removeVarRow = (index: number) => {
    setVarRows((rows) => rows.filter((_, i) => i !== index));
  };

  const saveVars = async () => {
    if (!service) return;
    const payload = varRows
      .filter((row) => row.key.trim())
      .map((row) => ({
        key: row.key.trim(),
        value: row.value,
        is_secret: row.is_secret,
      }));
    setSavingVars(true);
    try {
      const list = await saveMcpVars(service.id, payload);
      applyVars(list);
      notifySuccess(
        "变量已保存",
        "修改服务变量后需要重启服务才生效（RESTART REQUIRED）",
      );
    } catch (err) {
      notifyError("保存失败", errorText(err, "请检查变量名与值"));
    } finally {
      setSavingVars(false);
    }
  };

  const start = async () => {
    if (!service) return;
    setBusy(true);
    try {
      const result = await startMcpService(service.id);
      notifySuccess(
        "已启动",
        `PID ${result.pid} · 端口 ${result.port} · ${result.tool_count} 个工具`,
      );
      await load();
    } catch (err) {
      notifyError("启动失败", errorText(err, "请检查版本、变量与启动命令"));
      await load();
    } finally {
      setBusy(false);
    }
  };

  const stop = async () => {
    if (!service) return;
    setBusy(true);
    try {
      const stopped = await stopMcpService(service.id);
      notifySuccess("已停止", stopped ? "进程已终止" : "进程原本未运行");
      await load();
    } catch (err) {
      notifyError("停止失败", errorText(err, "请稍后重试"));
    } finally {
      setBusy(false);
    }
  };

  const openCreateVersion = () => {
    setVersionChangeNote("");
    setVersionFiles({ "pyproject.toml": "", "main.py": "", "README.md": "" });
    openVersion();
  };

  const submitVersion = async () => {
    if (!service) return;
    const files = VERSION_FILE_PATHS.filter((path) =>
      versionFiles[path].trim(),
    ).map((path) => ({ path, content: versionFiles[path] }));
    if (files.length === 0) {
      notifyError("无法归档", "至少填写一个文件内容");
      return;
    }
    setCreatingVersion(true);
    try {
      const created = await createMcpVersion(
        service.id,
        files,
        versionChangeNote.trim() || null,
      );
      notifySuccess(
        "已归档",
        `V${created.version_no} · ${created.file_count} 个文件`,
      );
      closeVersion();
      await load();
    } catch (err) {
      notifyError("归档失败", errorText(err, "请检查对象存储配置"));
    } finally {
      setCreatingVersion(false);
    }
  };

  const rollback = (version: McpVersionView) => {
    if (!service) return;
    modals.openConfirmModal({
      title: "切换默认版本",
      children: (
        <Text size="sm">
          将默认版本切换到 V{version.version_no}
          ？当前进程会被停止，点击「启动」后按新版本运行。
        </Text>
      ),
      labels: { confirm: "切换", cancel: "取消" },
      onConfirm: async () => {
        try {
          await rollbackMcpVersion(service.id, version.id);
          notifySuccess(
            "已切换默认版本",
            `V${version.version_no}；点击「启动」后用新版本运行`,
          );
          await load();
        } catch (err) {
          notifyError("回滚失败", errorText(err, "请稍后重试"));
        }
      },
    });
  };

  const removeVersion = (version: McpVersionView) => {
    modals.openConfirmModal({
      title: "删除版本",
      children: (
        <Text size="sm">
          确认删除 V{version.version_no}？将同时清理 OSS
          上的版本文件（默认版本不能删除）。
        </Text>
      ),
      labels: { confirm: "删除", cancel: "取消" },
      confirmProps: { color: "red" },
      onConfirm: async () => {
        try {
          await deleteMcpVersion(version.id);
          notifySuccess("已删除版本", `V${version.version_no}`);
          await load();
        } catch (err) {
          notifyError("删除失败", errorText(err, "默认版本不能删除"));
        }
      },
    });
  };

  if (loading) {
    return (
      <Layout>
        <Group justify="center" py="xl">
          <Loader size="sm" />
        </Group>
      </Layout>
    );
  }

  return (
    <Layout>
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
      <Group justify="space-between" mb="md">
        <Group gap="sm">
          <ActionIcon variant="subtle" onClick={() => router.push("/mcp")}>
            <IconArrowLeft size={18} />
          </ActionIcon>
          <div>
            <Title order={3}>
              {service?.display_name || service?.name || "MCP 服务"}
            </Title>
            <Text size="xs" c="dimmed">
              {service?.name ?? serviceId}
            </Text>
          </div>
          {service && (
            <Badge
              color={MCP_STATUS_COLOR[service.status] ?? "gray"}
              variant="light"
            >
              {MCP_STATUS_LABEL[service.status] ?? service.status}
            </Badge>
          )}
        </Group>
        <Group gap="sm">
          <Button variant="light" onClick={() => void load()}>
            刷新
          </Button>
          <Button
            variant="light"
            onClick={() => void discover()}
            disabled={!service}
          >
            发现工具
          </Button>
          {service?.connection_mode === "local" && (
            <>
              <Button
                leftSection={<IconPlayerPlay size={16} />}
                loading={busy}
                onClick={() => void start()}
                disabled={!service}
              >
                启动
              </Button>
              <Button
                variant="light"
                color="orange"
                leftSection={<IconPlayerStop size={16} />}
                loading={busy}
                onClick={() => void stop()}
                disabled={!service}
              >
                停止
              </Button>
            </>
          )}
          <Button
            variant="light"
            onClick={() => void test()}
            disabled={!service}
          >
            测试连接
          </Button>
        </Group>
      </Group>

      {service && (
        <Paper withBorder p="md" mb="md">
          <Stack gap="xs">
            <Group gap="xl" wrap="wrap">
              <Text size="sm">
                <Text span c="dimmed">
                  传输：
                </Text>
                {MCP_TRANSPORT_LABEL[service.transport] ?? service.transport}
              </Text>
              <Text size="sm">
                <Text span c="dimmed">
                  端点：
                </Text>
                {service.endpoint_url ?? "-"}
              </Text>
              <Text size="sm">
                <Text span c="dimmed">
                  认证头：
                </Text>
                {service.has_headers ? "已保存（AES-GCM 密文）" : "未配置"}
              </Text>
            </Group>
            {service.description && (
              <Text size="sm" c="dimmed">
                {service.description}
              </Text>
            )}
            {service.last_error && (
              <Alert
                icon={<IconAlertCircle size={16} />}
                color="red"
                variant="light"
              >
                {service.last_error}
              </Alert>
            )}
          </Stack>
        </Paper>
      )}

      <Paper withBorder mb="md">
        <Group justify="space-between" p="sm">
          <Group gap="sm">
            <Text fw={500}>工具清单</Text>
            <Badge variant="light">{tools.length}</Badge>
          </Group>
          <Tooltip label="调用 tools/list 并回写工具表">
            <Button
              size="xs"
              variant="subtle"
              onClick={() => void discover()}
              disabled={!service}
            >
              重新发现
            </Button>
          </Tooltip>
        </Group>
        {tools.length === 0 ? (
          <Text c="dimmed" size="sm" ta="center" py="xl">
            尚未发现工具：先「测试连接」确认连通，再「发现工具」。
          </Text>
        ) : (
          <Table striped highlightOnHover verticalSpacing="xs">
            <Table.Thead>
              <Table.Tr>
                <Table.Th>工具</Table.Th>
                <Table.Th>说明</Table.Th>
                <Table.Th w={80}>参数</Table.Th>
                <Table.Th w={100}>只读</Table.Th>
                <Table.Th w={110} />
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {tools.map((tool) => {
                const schema = tool.input_schema as {
                  properties?: Record<string, unknown>;
                };
                const paramCount = Object.keys(schema?.properties ?? {}).length;
                return (
                  <Table.Tr key={tool.name}>
                    <Table.Td>
                      <Text size="sm" fw={500}>
                        {tool.name}
                      </Text>
                    </Table.Td>
                    <Table.Td>
                      <Text size="sm" c="dimmed" lineClamp={2}>
                        {tool.description ?? "-"}
                      </Text>
                    </Table.Td>
                    <Table.Td>
                      <Badge variant="light">{paramCount}</Badge>
                    </Table.Td>
                    <Table.Td>
                      <Badge
                        color={tool.read_only ? "teal" : "orange"}
                        variant="light"
                      >
                        {tool.read_only ? "只读" : "写操作"}
                      </Badge>
                    </Table.Td>
                    <Table.Td>
                      <Button
                        size="xs"
                        variant="light"
                        leftSection={<IconPlayerPlay size={14} />}
                        onClick={() => openExecute(tool)}
                        disabled={!service}
                      >
                        执行
                      </Button>
                    </Table.Td>
                  </Table.Tr>
                );
              })}
            </Table.Tbody>
          </Table>
        )}
      </Paper>

      <Paper withBorder>
        <Group justify="space-between" p="sm">
          <div>
            <Group gap="sm">
              <Text fw={500}>服务变量</Text>
              <Badge variant="light">{varRows.length}</Badge>
            </Group>
            <Text size="xs" c="dimmed">
              值只显示掩码 `******`；修改后需重启服务生效（RESTART REQUIRED）
            </Text>
          </div>
          <Group gap="sm">
            <Button
              variant="light"
              size="xs"
              leftSection={<IconPlus size={14} />}
              onClick={addVarRow}
            >
              新增变量
            </Button>
            <Button
              size="xs"
              loading={savingVars}
              onClick={() => void saveVars()}
            >
              保存变量
            </Button>
          </Group>
        </Group>
        <Table verticalSpacing="xs">
          <Table.Thead>
            <Table.Tr>
              <Table.Th w={220}>变量名</Table.Th>
              <Table.Th>值</Table.Th>
              <Table.Th w={90}>敏感</Table.Th>
              <Table.Th w={60} />
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {varRows.map((row, index) => (
              <Table.Tr key={`${row.key}-${index}`}>
                <Table.Td>
                  <TextInput
                    size="xs"
                    placeholder="TOWER_TOKEN"
                    value={row.key}
                    onChange={(event) =>
                      updateVarRow(index, {
                        key: event.currentTarget.value,
                      })
                    }
                  />
                </Table.Td>
                <Table.Td>
                  <TextInput
                    size="xs"
                    placeholder="填写新值；****** 表示沿用原值"
                    value={row.value}
                    onChange={(event) =>
                      updateVarRow(index, {
                        value: event.currentTarget.value,
                      })
                    }
                  />
                </Table.Td>
                <Table.Td>
                  <Switch
                    size="xs"
                    checked={row.is_secret}
                    onChange={(event) =>
                      updateVarRow(index, {
                        is_secret: event.currentTarget.checked,
                      })
                    }
                  />
                </Table.Td>
                <Table.Td>
                  <Tooltip label="删除该变量（保存后生效）">
                    <ActionIcon
                      variant="subtle"
                      color="red"
                      onClick={() => removeVarRow(index)}
                    >
                      <IconTrash size={16} />
                    </ActionIcon>
                  </Tooltip>
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
        {varRows.length === 0 && (
          <Text c="dimmed" size="sm" ta="center" py="lg">
            暂无变量。用于注入环境变量（地址 / 账号 /
            密码），空值不会覆盖代码默认值。
          </Text>
        )}
      </Paper>

      <Paper withBorder mt="md">
        <Group justify="space-between" p="sm">
          <Group gap="sm">
            <Text fw={500}>启动日志</Text>
            <Badge variant="light" color={logs?.running ? "teal" : "gray"}>
              {logs?.running ? `运行中 · PID ${logs.pid ?? "-"}` : "未运行"}
            </Badge>
          </Group>
          <Button
            size="xs"
            variant="light"
            leftSection={<IconRefresh size={14} />}
            onClick={() => void refreshLogs(serviceId)}
          >
            刷新日志
          </Button>
        </Group>
        <Code
          block
          style={{ maxHeight: 260, overflow: "auto", whiteSpace: "pre-wrap" }}
        >
          {logs && logs.lines.length > 0
            ? logs.lines.join("\n")
            : "暂无日志（启动后自动收集，敏感值已脱敏）"}
        </Code>
      </Paper>

      <Paper withBorder mt="md">
        <Group justify="space-between" p="sm">
          <Group gap="sm">
            <Text fw={500}>版本</Text>
            <Badge variant="light">{versions.length}</Badge>
          </Group>
          <Button
            size="xs"
            variant="light"
            leftSection={<IconUpload size={14} />}
            onClick={openCreateVersion}
            disabled={!service}
          >
            归档新版本
          </Button>
        </Group>
        {versions.length === 0 ? (
          <Text c="dimmed" size="sm" ta="center" py="lg">
            暂无版本。归档标准三文件后即可启动本机
            MCP（首个版本自动成为默认版本）。
          </Text>
        ) : (
          <Table verticalSpacing="xs">
            <Table.Thead>
              <Table.Tr>
                <Table.Th w={100}>版本</Table.Th>
                <Table.Th w={90}>文件</Table.Th>
                <Table.Th w={100}>大小</Table.Th>
                <Table.Th w={90}>默认</Table.Th>
                <Table.Th>说明</Table.Th>
                <Table.Th w={170}>创建时间</Table.Th>
                <Table.Th w={170} />
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {versions.map((version) => (
                <Table.Tr key={version.id}>
                  <Table.Td>
                    <Text size="sm" fw={500}>
                      V{version.version_no}
                    </Text>
                    <Text size="xs" c="dimmed">
                      {version.source}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    <Badge variant="light">{version.file_count}</Badge>
                  </Table.Td>
                  <Table.Td>
                    <Text size="xs" c="dimmed">
                      {(version.size_bytes / 1024).toFixed(1)} KB
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    {version.is_default ? (
                      <Badge color="teal" variant="light">
                        默认
                      </Badge>
                    ) : (
                      <Text size="xs" c="dimmed">
                        -
                      </Text>
                    )}
                  </Table.Td>
                  <Table.Td>
                    <Text size="xs" c="dimmed" lineClamp={1}>
                      {version.change_note ?? "-"}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    <Text size="xs" c="dimmed">
                      {new Date(version.created_at).toLocaleString()}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    <Group gap={4} justify="flex-end">
                      <Tooltip label="设为默认版本">
                        <ActionIcon
                          variant="subtle"
                          disabled={version.is_default}
                          onClick={() => rollback(version)}
                        >
                          <IconHistory size={16} />
                        </ActionIcon>
                      </Tooltip>
                      <Tooltip label="删除版本">
                        <ActionIcon
                          variant="subtle"
                          color="red"
                          disabled={version.is_default}
                          onClick={() => removeVersion(version)}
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
        opened={execOpened}
        onClose={closeExec}
        title={`执行工具：${execTool?.name ?? ""}`}
        size="lg"
      >
        {execTool && (
          <Stack gap="sm">
            {execTool.description && (
              <Text size="sm" c="dimmed">
                {execTool.description}
              </Text>
            )}
            <SchemaForm
              schema={execTool.input_schema}
              values={execValues}
              onChange={setExecValues}
            />
            {(!execTool.read_only || execTool.requires_confirm) && (
              <>
                <Alert color="orange" variant="light">
                  该工具会修改远端状态，请确认后执行。
                </Alert>
                <Checkbox
                  checked={execConfirm}
                  onChange={(event) =>
                    setExecConfirm(event.currentTarget.checked)
                  }
                  label="我已确认执行该写操作"
                />
              </>
            )}
            <Group justify="flex-end">
              <Button variant="default" onClick={closeExec}>
                关闭
              </Button>
              <Button loading={executing} onClick={() => void submitExecute()}>
                执行
              </Button>
            </Group>
            {execResult?.error && (
              <Alert color="red" variant="light">
                {execResult.error}
              </Alert>
            )}
            {execResult?.result !== null &&
              execResult?.result !== undefined && (
                <>
                  <Text size="xs" c="dimmed">
                    结果（{execResult.duration_ms}ms）
                  </Text>
                  <Code
                    block
                    style={{
                      maxHeight: 320,
                      overflow: "auto",
                      whiteSpace: "pre-wrap",
                    }}
                  >
                    {JSON.stringify(execResult.result, null, 2)}
                  </Code>
                </>
              )}
          </Stack>
        )}
      </Modal>

      <Modal
        opened={versionOpened}
        onClose={closeVersion}
        title="归档新版本（标准三文件）"
        size="lg"
      >
        <Stack gap="sm">
          <Alert color="blue" variant="light">
            文件会写入 OSS 的 mcp/{service?.name ?? "service"}/vN
            目录；首个版本自动成为默认版本，后续版本需手动切换。
          </Alert>
          {VERSION_FILE_PATHS.map((path) => (
            <Textarea
              key={path}
              label={path}
              minRows={path === "README.md" ? 2 : 5}
              autosize
              value={versionFiles[path]}
              placeholder={`粘贴 ${path} 内容`}
              onChange={(event) =>
                setVersionFiles({
                  ...versionFiles,
                  [path]: event.currentTarget.value,
                })
              }
            />
          ))}
          <TextInput
            label="变更说明"
            placeholder="可选，例如：修复空变量导致的崩溃"
            value={versionChangeNote}
            onChange={(event) =>
              setVersionChangeNote(event.currentTarget.value)
            }
          />
          <Group justify="flex-end">
            <Button variant="default" onClick={closeVersion}>
              取消
            </Button>
            <Button
              leftSection={<IconUpload size={16} />}
              loading={creatingVersion}
              onClick={() => void submitVersion()}
            >
              归档
            </Button>
          </Group>
        </Stack>
      </Modal>
    </Layout>
  );
}

/** 详情页入口：静态导出要求 `useSearchParams` 被 Suspense 包裹 */
export default function McpDetailPage() {
  return (
    <Suspense
      fallback={
        <Center py="xl">
          <Loader size="sm" />
        </Center>
      }
    >
      <McpDetailInner />
    </Suspense>
  );
}
