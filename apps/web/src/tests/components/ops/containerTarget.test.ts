/**
 * 容器运维抽屉目标映射测试（`workTargetFromLink`）
 *
 * 关注点：终端是否可用的判定来源必须是「连接级开关 ∧ 服务端环境开关」，
 * 即后端 `OpsConnectionView.exec_available`；旧后端没有该字段时才回退到 `exec_enabled`。
 */

import { workTargetFromLink } from '@/components/Ops/containerTarget';
import type { OpsConnectionView, OpsResourceLinkView } from '@/services/opsService';

function connection(overrides: Partial<OpsConnectionView> = {}): OpsConnectionView {
    return {
        id: '10',
        name: '本机',
        provider: 'docker',
        provider_label: 'Docker',
        endpoint: 'tcp://127.0.0.1:2376',
        auth_type: 'mutual_tls_inline',
        has_credential: true,
        credential_hint: '客户端证书 PEM（CA / 证书 / 私钥）已加密保存',
        namespace: null,
        timeout_secs: 15,
        docker_api_version: null,
        max_items: 200,
        poll_interval_secs: 300,
        enabled: true,
        exec_enabled: true,
        exec_available: true,
        tier: 'local',
        risk_hints: [],
        last_collect_at: null,
        last_error: null,
        created_at: null,
        updated_at: null,
        ...overrides,
    };
}

function dockerLink(overrides: Partial<OpsResourceLinkView> = {}): OpsResourceLinkView {
    return {
        id: '1',
        connection_id: '10',
        connection_name: '本机',
        provider: 'docker',
        resource_uid: 'docker://127.0.0.1:2376/container/3806ed1e684e',
        resource_kind: 'container',
        display_name: 'web-1',
        asset_id: null,
        asset_no: null,
        status_snapshot: 'running',
        raw_state: 'running',
        parent_uid: null,
        attributes: null,
        first_seen_at: null,
        last_seen_at: null,
        ...overrides,
    };
}

function k8sPodLink(overrides: Partial<OpsResourceLinkView> = {}): OpsResourceLinkView {
    return {
        ...dockerLink(),
        provider: 'k8s',
        resource_uid: 'k8s://10.0.0.8:6443/pod/default/web-0',
        resource_kind: 'pod',
        display_name: 'web-0',
        attributes: { container_names: ['app', 'sidecar'] },
        ...overrides,
    };
}

describe('workTargetFromLink 终端可用性判定', () => {
    it('连接级与服务端环境开关都开启时 execAvailable 为 true', () => {
        const target = workTargetFromLink(dockerLink(), [connection()]);
        expect(target).not.toBeNull();
        expect(target?.execEnabled).toBe(true);
        expect(target?.execAvailable).toBe(true);
    });

    it('连接已允许但服务端未启用（exec_available=false）时 execAvailable 为 false', () => {
        const target = workTargetFromLink(dockerLink(), [connection({ exec_available: false })]);
        expect(target?.execEnabled).toBe(true);
        expect(target?.execAvailable).toBe(false);
    });

    it('旧后端缺少 exec_available 时回退到连接级开关', () => {
        const legacy = connection();
        delete legacy.exec_available;
        expect(workTargetFromLink(dockerLink(), [legacy])?.execAvailable).toBe(true);

        delete (legacy as Partial<OpsConnectionView>).exec_enabled;
        // exec_enabled 也没有（异常响应）时按不可用处理，避免误放行
        expect(workTargetFromLink(dockerLink(), [legacy])?.execAvailable).toBe(false);
    });

    it('K8s Pod 目标带出容器列表且同样遵循可用性判定', () => {
        const target = workTargetFromLink(k8sPodLink(), [connection({ exec_available: false })]);
        expect(target?.provider).toBe('k8s');
        expect(target?.namespace).toBe('default');
        expect(target?.pod).toBe('web-0');
        expect(target?.containers).toEqual(['app', 'sidecar']);
        expect(target?.containerName).toBe('app');
        expect(target?.execAvailable).toBe(false);
    });

    it('连接缺失时终端一律不可用', () => {
        const target = workTargetFromLink(dockerLink({ connection_id: '404' }), [connection()]);
        expect(target?.execEnabled).toBe(false);
        expect(target?.execAvailable).toBe(false);
    });
});
