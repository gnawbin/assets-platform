"use client";

/**
 * 按 MCP `inputSchema` 动态渲染表单（P1）
 *
 * 支持 JSON Schema 的常用子集：string / number / integer / boolean / enum /
 * object / array（对象与数组用 JSON 文本域），`required` 与 `description` 直接展示。
 * 不引入任何表单库：与全仓「Mantine + 受控组件」的写法保持一致。
 */

import React, { useEffect, useMemo } from "react";
import {
  Checkbox,
  NumberInput,
  Select,
  Stack,
  Text,
  Textarea,
  TextInput,
} from "@mantine/core";

/** 最小 JSON Schema 形状 */
export interface JsonSchema {
  type?: string;
  title?: string;
  description?: string;
  default?: unknown;
  enum?: unknown[];
  properties?: Record<string, JsonSchema>;
  required?: string[];
}

interface SchemaFormProps {
  /** 工具入参 schema（后端 `mcp_tool.input_schema`） */
  schema: Record<string, unknown> | null | undefined;
  /** 当前值（受控） */
  values: Record<string, unknown>;
  /** 变更回调 */
  onChange: (values: Record<string, unknown>) => void;
}

export default function SchemaForm({
  schema,
  values,
  onChange,
}: SchemaFormProps) {
  const root = useMemo(() => (schema ?? {}) as JsonSchema, [schema]);
  const properties = useMemo(() => root.properties ?? {}, [root]);
  const required = useMemo(() => new Set(root.required ?? []), [root]);

  // 把 schema 里的 default 回填到空值（只在缺省时补，不覆盖用户输入）
  useEffect(() => {
    const next: Record<string, unknown> = { ...values };
    let changed = false;
    for (const [name, prop] of Object.entries(properties)) {
      if (!(name in next) && prop.default !== undefined) {
        next[name] = prop.default;
        changed = true;
      }
    }
    if (changed) onChange(next);
    // 仅在 schema 变化时回填
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [schema]);

  const entries = Object.entries(properties);
  if (entries.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        该工具没有参数。
      </Text>
    );
  }

  const setValue = (name: string, value: unknown) =>
    onChange({ ...values, [name]: value });

  return (
    <Stack gap="sm">
      {entries.map(([name, prop]) => {
        const label = prop.title ? `${name}（${prop.title}）` : name;
        const description =
          [prop.description, required.has(name) ? "必填" : null]
            .filter(Boolean)
            .join(" · ") || undefined;
        const value = values[name];

        if (Array.isArray(prop.enum) && prop.enum.length > 0) {
          return (
            <Select
              key={name}
              label={label}
              description={description}
              data={prop.enum.map((item) => String(item))}
              value={value == null ? null : String(value)}
              onChange={(next) => setValue(name, next)}
              clearable={!required.has(name)}
            />
          );
        }

        switch (prop.type) {
          case "boolean":
            return (
              <Checkbox
                key={name}
                label={label}
                description={description}
                checked={Boolean(value)}
                onChange={(event) =>
                  setValue(name, event.currentTarget.checked)
                }
              />
            );
          case "integer":
          case "number":
            return (
              <NumberInput
                key={name}
                label={label}
                description={description}
                value={typeof value === "number" ? value : undefined}
                allowDecimal={prop.type === "number"}
                onChange={(next) =>
                  setValue(name, typeof next === "number" ? next : null)
                }
              />
            );
          case "object":
          case "array": {
            const fallback = prop.type === "array" ? [] : {};
            const text =
              typeof value === "string"
                ? value
                : JSON.stringify(value ?? fallback, null, 2);
            return (
              <Textarea
                key={name}
                label={label}
                description={
                  description ? `${description} · JSON 格式` : "JSON 格式"
                }
                minRows={3}
                autosize
                value={text}
                onChange={(event) => {
                  const raw = event.currentTarget.value;
                  try {
                    setValue(name, JSON.parse(raw));
                  } catch {
                    // 保留原始文本，提交时由后端返回参数错误
                    setValue(name, raw);
                  }
                }}
              />
            );
          }
          default:
            return (
              <TextInput
                key={name}
                label={label}
                description={description}
                value={value == null ? "" : String(value)}
                onChange={(event) => setValue(name, event.currentTarget.value)}
              />
            );
        }
      })}
    </Stack>
  );
}
