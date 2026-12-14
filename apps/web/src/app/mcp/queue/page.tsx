"use client";

/**
 * MCP 生成队列（P3）
 *
 * 数据来源：`GET /api/mcp/tasks`（租户 `task_ticket`，`task_type=mcp_generate`）。
 * - 有 `pending` / `running` 任务时每 4 秒轮询，全部终态后自动停止；
 * - 失败 / 已完成任务可重试（按原参数重新入队）或删除；
 * - 生成中禁止删除（后端 400，前端按钮禁用）。
 */

import React, { useCallback, useEffect, useMemo, useState } from "react";
import { useRouter } from "next/navigation";
import Layout from "@/components/Layout";
import {
  ActionIcon,
  Alert,
  Badge,
  Button,
  Group,
  Loader,
  Paper,
  Progress,
  Select,
  Switch,
  Table,
  Text,
  Title,
  Tooltip,
} from "@mantine/core";
import { modals } from "@mantine/modals";
import {
  IconAlertCircle,
  IconExternalLink,
  IconRefresh,
  IconRotateClockwise,
  IconTrash,
} from "@tabler/icons-react";
import { notifyError, notifySuccess } from "@/utils/notify";
import {
  MCP_STATUS_COLOR,
  MCP_STATUS_LABEL,
  deleteMcpTask,
  isMcpTaskTerminal,
  listMcpTasks,
  retryMcpTask,
  type McpTaskView,
} from "@/services/mcpService";

/** 轮询间隔（毫秒） */
const REFRESH_INTERVAL_MS = 4000;

const STATUS_OPTIONS = [
  { value: "all", label: "全部状态" },
  { value: "pending", label: "排队中" },
  { value: "running", label: "生成中" },
  { value: "completed", label: "已完成" },
  { value: "failed", label: "失败" },
] as const;

const STAGE_LABEL: Record<string, string> = {
  queued: "已入队",
  llm: "调模型",
  validate: "校验",
  archive: "归档 OSS",
  start: "启动",
  done: "完成",
};

function formatTime(value: string | null): string {
  if (!value) return "-";
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? "-" : date.toLocaleString();
}

export default function McpQueuePage() {
  const router = useRouter();
  const [tasks, setTasks] = useState<McpTaskView[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [statusFilter, setStatusFilter] = useState<string>("all");
  const [autoRefresh, setAutoRefresh] = useState(true);

  const load = useCallback(async () => {
    try {
      setError(null);
      setTasks(
        await listMcpTasks(
          statusFilter === "all" ? {} : { status: statusFilter },
        ),
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : "加载生成队列失败");
    } finally {
      setLoading(false);
    }
  }, [statusFilter]);

  useEffect(() => {
    setLoading(true);
    void load();
  }, [load]);

  // 有进行中任务时才轮询
  const hasActive = useMemo(
    () => tasks.some((task) => !isMcpTaskTerminal(task.status)),
    [tasks],
  );

  useEffect(() => {
    if (!autoRefresh || !hasActive) return;
    const timer = window.setInterval(() => {
      void load();
    }, REFRESH_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, [autoRefresh, hasActive, load]);

  const retry = async (task: McpTaskView) => {
    try {
      const result = await retryMcpTask(task.taskId);
      notifySuccess("已重新入队", `新任务 ${result.taskId.slice(0, 8)}…`);
      await load();
    } catch (err) {
      notifyError(
        "重试失败",
        err instanceof Error ? err.message : "请稍后重试",
      );
    }
  };

  const remove = (task: McpTaskView) => {
    modals.openConfirmModal({
      title: "删除任务",
      children: (
        <Text size="sm">
          确认删除该生成任务记录？不影响已归档的服务与版本。
        </Text>
      ),
      labels: { confirm: "删除", cancel: "取消" },
      confirmProps: { color: "red" },
      onConfirm: async () => {
        try {
          await deleteMcpTask(task.taskId);
          notifySuccess("已删除", task.taskId.slice(0, 8));
          await load();
        } catch (err) {
          notifyError(
            "删除失败",
            err instanceof Error ? err.message : "生成中禁止删除",
          );
        }
      },
    });
  };

  return (
    <Layout>
      <Group justify="space-between" mb="md">
        <div>
          <Title order={3}>MCP 队列</Title>
          <Text size="xs" c="dimmed">
            生成 / 修改任务异步执行：调模型 → 校验 → 归档 OSS → 启动（
            {REFRESH_INTERVAL_MS / 1000}s 轮询）
          </Text>
        </div>
        <Group gap="sm">
          <Switch
            checked={autoRefresh}
            onChange={(event) => setAutoRefresh(event.currentTarget.checked)}
            label="自动刷新"
            size="sm"
          />
          <Select
            data={[...STATUS_OPTIONS]}
            value={statusFilter}
            onChange={(value) => setStatusFilter(value ?? "all")}
            allowDeselect={false}
            w={140}
            size="xs"
          />
          <Tooltip label="立即刷新">
            <ActionIcon
              variant="light"
              onClick={() => void load()}
              loading={loading}
            >
              <IconRefresh size={16} />
            </ActionIcon>
          </Tooltip>
          <Button
            size="xs"
            leftSection={<IconExternalLink size={14} />}
            onClick={() => router.push("/mcp")}
          >
            生成新 MCP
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
        {loading && tasks.length === 0 ? (
          <Group justify="center" py="xl">
            <Loader size="sm" />
          </Group>
        ) : tasks.length === 0 ? (
          <Text c="dimmed" size="sm" ta="center" py="xl">
            暂无生成任务。到「MCP 服务」页点击「生成 MCP」提交需求。
          </Text>
        ) : (
          <Table striped highlightOnHover verticalSpacing="xs">
            <Table.Thead>
              <Table.Tr>
                <Table.Th w={140}>任务</Table.Th>
                <Table.Th w={90}>状态</Table.Th>
                <Table.Th w={100}>阶段</Table.Th>
                <Table.Th w={200}>进度</Table.Th>
                <Table.Th w={70}>重试</Table.Th>
                <Table.Th w={170}>创建时间</Table.Th>
                <Table.Th w={110} />
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {" "}
              {tasks.map((task) => {
                const terminal = isMcpTaskTerminal(task.status);
                return (
                  <Table.Tr key={task.taskId}>
                    <Table.Td>
                      <Text size="xs" ff="monospace">
                        {task.taskId.slice(0, 8)}…
                      </Text>
                      {task.error && (
                        <Text size="xs" c="red" lineClamp={2}>
                          {task.error}
                        </Text>
                      )}
                    </Table.Td>
                    <Table.Td>
                      <Badge
                        color={MCP_STATUS_COLOR[task.status] ?? "gray"}
                        variant="light"
                      >
                        {MCP_STATUS_LABEL[task.status] ?? task.status}
                      </Badge>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs" c="dimmed">
                        {task.stage
                          ? (STAGE_LABEL[task.stage] ?? task.stage)
                          : "-"}
                      </Text>
                    </Table.Td>
                    <Table.Td>
                      <Progress
                        value={task.progress}
                        size="sm"
                        color={task.status === "failed" ? "red" : undefined}
                        animated={task.status === "running"}
                      />
                      <Text size="xs" c="dimmed">
                        {task.progress}%
                      </Text>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs" c="dimmed">
                        {task.attempts}
                      </Text>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs" c="dimmed">
                        {formatTime(task.createdAt)}
                      </Text>
                    </Table.Td>
                    <Table.Td>
                      <Group gap={4} justify="flex-end">
                        <Tooltip label="查看服务">
                          <ActionIcon
                            variant="subtle"
                            disabled={!task.refId}
                            onClick={() =>
                              task.refId &&
                              router.push(`/mcp/detail?serviceId=${task.refId}`)
                            }
                          >
                            <IconExternalLink size={16} />
                          </ActionIcon>
                        </Tooltip>
                        <Tooltip label="重试（按原参数）">
                          <ActionIcon
                            variant="subtle"
                            disabled={!terminal}
                            onClick={() => void retry(task)}
                          >
                            <IconRotateClockwise size={16} />
                          </ActionIcon>
                        </Tooltip>
                        <Tooltip label="删除（生成中禁止）">
                          <ActionIcon
                            variant="subtle"
                            color="red"
                            disabled={!terminal}
                            onClick={() => remove(task)}
                          >
                            <IconTrash size={16} />
                          </ActionIcon>
                        </Tooltip>
                      </Group>
                    </Table.Td>
                  </Table.Tr>
                );
              })}
            </Table.Tbody>
          </Table>
        )}
      </Paper>

      <Text size="xs" c="dimmed" mt="md">
        提示：生成任务需要 `TASK_QUEUE_MODE=queue` 且已配置 LLM
        厂商；启动阶段仅在 `MCP_RUNTIME_MODE=local` 时执行。
      </Text>
    </Layout>
  );
}
