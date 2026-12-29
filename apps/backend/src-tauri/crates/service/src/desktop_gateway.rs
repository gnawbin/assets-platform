//! Devolutions Gateway 接入（RDP 拓扑 B：令牌签发）
//!
//! 归属：[`docs/运维终端/远程桌面（RDP+VNC）实施方案.md`](../../../../../docs/运维终端/远程桌面（RDP+VNC）实施方案.md)
//! §9.3.3（G1–G3）
//!
//! 拓扑 B = 浏览器 → 平台 `session_ws` → 平台 WS 客户端 → Gateway `/jet/rdp` → 目标 3389。
//! 平台仍是唯一对外入口（票据 / 准入 / 并发 / 审计都不变），本模块只负责**签那张给网关看
//! 的关联令牌**；与网关的 WebSocket 建连在 api 层（`api/src/desktop_gateway.rs`）。
//!
//! 三条实机结论（§9.3.3，勿凭直觉改）：
//! 1. 令牌**不在握手层**：由前端放进 RDCleanPath PDU 的 `proxy_auth`，网关解析 PDU 时才验签；
//! 2. 令牌必须是 **RS256 + `cty: ASSOCIATION`**（header 里两个字段都要），
//!    且只能由网关的 **provisioner 私钥**签 —— delegation / sub-provisioner 公钥在
//!    2027.1.0 下都验不过（实测）；
//! 3. `dst_hst` 必须与浏览器 `withDestination()` 的目标**逐字一致**（`host:port`）。

use std::sync::OnceLock;

use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use tracing::warn;

/// 默认令牌有效期（秒）。网关自己的 `New-DGatewayToken` 默认是 120s；平台默认取 60s
/// （与一次性 WS 票据同量级：令牌只用于「建连那一刻」的验签，用完即失效）
const DEFAULT_TOKEN_TTL_SECS: u64 = 60;
/// `jet_ap`：协议（RDP 转发走 `/jet/rdp`）
const JET_PROTOCOL_RDP: &str = "rdp";
/// `jet_cm`：连接方式（平台把连接转给网关，由网关连目标 = forward）
const JET_CONNECTION_MODE_FORWARD: &str = "fwd";

/// 未配置网关时的统一文案（`desktop_service::open_session` 与 api 的 503 判定共用）
///
/// 注意：`api/src/desktop_routes.rs::map_service_error` 按「含『未配置』」映射 503，
/// 改文案时两边要一起改。
pub const UNCONFIGURED: &str =
    "RDP 需要 Devolutions Gateway（DESKTOP_GATEWAY_URL / DESKTOP_GATEWAY_PROVISIONER_KEY 未配置）";

/// 网关接入配置（首次读取后缓存；改环境变量需重启，与 `desktop_service` 一致）
///
/// 刻意不实现 `Debug`：结构体里有私钥材料。
struct GatewayConfig {
    /// 网关 WS 入口，形如 `ws://127.0.0.1:7171/jet/rdp`（§9.3.3 G1：`/jet/rdp` 在 HTTP 口上）
    url: String,
    /// provisioner 私钥（PEM，PKCS#1 / PKCS#8 均可）；**绝不进日志**
    key_pem: Vec<u8>,
    /// 令牌有效期（秒）
    token_ttl_secs: u64,
}

/// 关联令牌的 payload（§9.3.3 G3：字段名就是网关认的名字，不要改名）
#[derive(Debug, Clone, Serialize, Deserialize)]
struct AssociationClaims {
    /// 签发时间（Unix 秒）
    iat: u64,
    /// 生效时间（Unix 秒）
    nbf: u64,
    /// 过期时间（Unix 秒）
    exp: u64,
    /// 令牌 id（一次性，防重放）
    jti: String,
    /// 协议：`rdp`
    jet_ap: String,
    /// 连接方式：`fwd`
    jet_cm: String,
    /// 关联 id（uuid v4，网关日志里用于把这次转发串起来）
    jet_aid: String,
    /// 目标地址 `host:port`（与浏览器 `withDestination()` 逐字一致）
    dst_hst: String,
}

fn config() -> Option<&'static GatewayConfig> {
    static CONFIG: OnceLock<Option<GatewayConfig>> = OnceLock::new();
    CONFIG.get_or_init(load_from_env).as_ref()
}

/// 首次调用时读环境变量（三个键，见实施方案 §10.4）
fn load_from_env() -> Option<GatewayConfig> {
    let Some(url) = env_trimmed("DESKTOP_GATEWAY_URL") else {
        return None;
    };
    let Some(raw_key) = env_trimmed("DESKTOP_GATEWAY_PROVISIONER_KEY") else {
        warn!(
            "DESKTOP_GATEWAY_URL 已配置但 DESKTOP_GATEWAY_PROVISIONER_KEY 缺失：RDP 目标将返回 503"
        );
        return None;
    };
    let Some(key_pem) = read_key_material(&raw_key) else {
        // 读不到私钥 = 签不出令牌，按「未配置」处理（RDP 503），不要把半残配置当成可用
        return None;
    };
    // 启动即验一次私钥能不能解析：把「配了但配错」提前到开会话之前（`open_session` 直接 503），
    // 而不是让用户拿到票据、连上 WS 之后才在签票那一步炸（§9.3.2 E）
    if let Err(err) = EncodingKey::from_rsa_pem(&key_pem) {
        warn!(error = %err, "DESKTOP_GATEWAY_PROVISIONER_KEY 不是可用的 RSA 私钥 PEM：RDP 将返回 503");
        return None;
    }
    let token_ttl_secs = env_trimmed("DESKTOP_GATEWAY_TOKEN_TTL_SECS")
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_TOKEN_TTL_SECS);
    Some(GatewayConfig {
        url,
        key_pem,
        token_ttl_secs,
    })
}

/// 私钥来源：**内联 PEM**（以 `-----` 开头，允许把换行写成字面 `\n`）或**文件路径**
///
/// 推荐生产用文件路径（`chmod 600`，不进 shell 历史）；容器 / 平台部署用内联 PEM 更省事。
/// 两条路都支持；读不到就是未配置。
fn read_key_material(raw: &str) -> Option<Vec<u8>> {
    if raw.starts_with("-----") {
        // .env.toml 单行写法：把字面 `\n` 还原成真换行
        let pem = raw.replace("\\n", "\n");
        return Some(pem.into_bytes());
    }
    match std::fs::read(raw) {
        Ok(bytes) => Some(bytes),
        Err(err) => {
            // 只记路径与错误，不记内容
            warn!(path = %raw, error = %err, "读取 Devolutions Gateway provisioner 私钥失败：RDP 将返回 503");
            None
        }
    }
}

fn env_trimmed(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// 网关是否已配置（RDP 会话的必要条件）
#[must_use]
pub fn is_configured() -> bool {
    config().is_some()
}

/// 网关 WS 入口（api 层建连用）
#[must_use]
pub fn gateway_url() -> Option<&'static str> {
    config().map(|cfg| cfg.url.as_str())
}

/// 当前生效的令牌有效期（秒）
#[must_use]
pub fn token_ttl_secs() -> u64 {
    config().map_or(DEFAULT_TOKEN_TTL_SECS, |cfg| cfg.token_ttl_secs)
}

/// 为 `dst_hst`（`host:port`）签一张关联令牌，返回 `(令牌, 有效期秒)`
///
/// # Errors
///
/// 网关未配置、目标地址为空、私钥无法解析或签名失败（错误文本**不含**私钥与令牌值）。
pub fn mint_association_token(dst_hst: &str) -> Result<(String, u64), String> {
    let cfg = config().ok_or_else(|| UNCONFIGURED.to_string())?;
    mint_with(&cfg.key_pem, cfg.token_ttl_secs, dst_hst)
}

/// 纯函数实现（便于单测：不读环境变量、不走 `OnceLock`）
fn mint_with(key_pem: &[u8], ttl_secs: u64, dst_hst: &str) -> Result<(String, u64), String> {
    if dst_hst.trim().is_empty() {
        return Err("缺少目标地址（dst_hst），无法签发 RDP 代理令牌".to_string());
    }
    let now = jsonwebtoken::get_current_timestamp();
    let claims = AssociationClaims {
        iat: now,
        nbf: now,
        exp: now.saturating_add(ttl_secs),
        jti: uuid::Uuid::new_v4().to_string(),
        jet_ap: JET_PROTOCOL_RDP.to_string(),
        jet_cm: JET_CONNECTION_MODE_FORWARD.to_string(),
        jet_aid: uuid::Uuid::new_v4().to_string(),
        dst_hst: dst_hst.to_string(),
    };
    // header 三个字段都不可省：alg 固定 RS256，typ / cty 是网关判定「关联令牌」的依据
    let mut header = Header::new(Algorithm::RS256);
    header.typ = Some("JWT".to_string());
    header.cty = Some("ASSOCIATION".to_string());
    let key = EncodingKey::from_rsa_pem(key_pem).map_err(|err| {
        format!(
            "Devolutions Gateway provisioner 私钥无法解析（DESKTOP_GATEWAY_PROVISIONER_KEY）：{err}"
        )
    })?;
    let token = jsonwebtoken::encode(&header, &claims, &key)
        .map_err(|err| format!("RDP 代理令牌签发失败：{err}"))?;
    Ok((token, ttl_secs))
}

#[cfg(test)]
mod tests {
    use super::{AssociationClaims, JET_CONNECTION_MODE_FORWARD, JET_PROTOCOL_RDP, mint_with};
    use jsonwebtoken::{Algorithm, DecodingKey, Validation};

    /// 仅用于单测的 RSA-2048 密钥对（**禁止用于任何真实环境**）
    const TEST_PRIVATE_KEY: &str = "\
-----BEGIN PRIVATE KEY-----
MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQCNOywyEPmxuK4m
Z06vBeKQoI/BZHdcHOgJlb0XQSc9X5Afygrk64o9gdYYuzmxj5AqcpsyPyGEtW6U
G7QhbW0Gi7Ds1uZgH4LU1wSYXIX1JV1IgkJ/MjN6rAWIiKknd7AWfuWY6fPB/EDI
Dy/8vHsrDHi66LOtlhcDNABiKOetjLkkqKd/Zfra+arbv1+7b4MIToxG1d97SUYm
oRYjZqN0FH/RGx1VUDjU+YNn3oWrRNqVrQN520qsvLYmI7CHPnZi1lY45FA5NAtF
cdCg7USIIrEN/eM2mwIc9yIelrOHAmFjJ+8VFoFMp5gBQ6YZkzm09XlefTgt2HP9
5DeaDNKJAgMBAAECggEAEIjet/7aSOcTBn5+TQnumFmf8veY7NEajnK4OGaBmlMb
m8krBNmZrfFLOEqFKudgrMONrXCMM04Ng+wJZwd5ZfSJUnUndBYEWnhQ+qiMa2LE
PNa5Q8yED+bfX/iF+0+tLzkMlt4/ElU+3V0/1EJZ1jSn1tQjIx3JFHAsYlGhLCV6
xzC11M5rTkYpAcjsJBsuGshAG6mrSNOocn2ir7F/1yVf7N+LxxMFrDTHFGCS34hB
vilKu6X9nTOlgsrV+ekPHfcVLA+2d+EQmZ91eZcWwWZ5V9hUP0X6lkdIqyRA4M3n
lsPNrZ0A6XkNutRHfsilsoG+cxLU54dlSODkXgc6nQKBgQDC4K36qdoAYCkYvlGZ
4FRR78RZxb3G4lt/XkmMcldxVXN8WdVIIY7VJFfaDBPgNdwkvZfnJjDd9zOtO2kQ
o9Xf2RMvRNW3U/+3TgsOV9YjOWfSfSmXA7d7mopAHA0h3l2TSyObhBUXbk1VpiiE
E+PSWxKdprE9GJDf/XiOVnOANQKBgQC5hw0d6DKdhvgQulzVmEQIGZ7lPhi9eEZg
QX7G/zOyHnR4F73sq5mpDD6gDY3ltRkgQ5DsN3tOA/E54cApmg4G0X1yzbD5e8MY
x37x9lOmlW5Dk1FLwNcaCCXEeecU45ksMZP0oSxNniBdTUjIJuUlkTT+37d+2pSy
5YwxKWM7hQKBgB9mlKIPPFFTLUwPXpaszulk+P5+HlYtoxCi4LcAtZZNbo5a60L0
JU+yy3UW/RzjkNVat19HiBg7/Nes+wDzZULsd2rmbIldv5aJvL5S6O5EEbaY9Fqg
/q+r9xrdakBK1EknklU8sylTXKKwY1bk3ZDHm/hLI8P0cWOmNAa7Z2EBAoGAfc3u
PxFtARS8sdstiEkwGK4G6TwqWpBsaGkBJr92tpmgMK8owou6Lr921+FZDyK2XwJy
Czu0CTrzIGTMgWlNiaIUhvyjvQkHSo48rqZyIsvBcWE8BzpEogpUUd63q5qKC0Wz
JncEK73GBH6bk92MFOVaIlphe0uM+aJeZhfCimECgYEAnDbnhqlDMG3mSe4V6/aZ
dUhFh29r8OoeX0sMB2jFgJnws6glgtAodpkGiecTQe30K+TdzlzyQNg9VhsbquAc
K0+So/BZO04N/14hGLkbE8gKsx23OLmP9kQJQ3BP3/ccErI357fxR8/Db6RTi8c2
DXV37ZM10PFunz6kfHe4v34=
-----END PRIVATE KEY-----
";
    /// 与 `TEST_PRIVATE_KEY` 配对的公钥（验签用）
    const TEST_PUBLIC_KEY: &str = "\
-----BEGIN PUBLIC KEY-----
MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAjTssMhD5sbiuJmdOrwXi
kKCPwWR3XBzoCZW9F0EnPV+QH8oK5OuKPYHWGLs5sY+QKnKbMj8hhLVulBu0IW1t
Bouw7NbmYB+C1NcEmFyF9SVdSIJCfzIzeqwFiIipJ3ewFn7lmOnzwfxAyA8v/Lx7
Kwx4uuizrZYXAzQAYijnrYy5JKinf2X62vmq279fu2+DCE6MRtXfe0lGJqEWI2aj
dBR/0RsdVVA41PmDZ96Fq0Tala0DedtKrLy2JiOwhz52YtZWOORQOTQLRXHQoO1E
iCKxDf3jNpsCHPciHpazhwJhYyfvFRaBTKeYAUOmGZM5tPV5Xn04Ldhz/eQ3mgzS
iQIDAQAB
-----END PUBLIC KEY-----
";

    /// 按网关口径验签（不校验 `exp` / `nbf`：这里只验「签名 + 指纹字段」）
    fn decode(token: &str) -> (jsonwebtoken::Header, AssociationClaims) {
        let mut validation = Validation::new(Algorithm::RS256);
        validation.validate_exp = false;
        validation.validate_nbf = false;
        validation.required_spec_claims.clear();
        let key = DecodingKey::from_rsa_pem(TEST_PUBLIC_KEY.as_bytes()).expect("测试公钥应可解析");
        let data = jsonwebtoken::decode::<AssociationClaims>(token, &key, &validation)
            .expect("令牌应能用配对公钥验签通过");
        (data.header, data.claims)
    }

    #[test]
    fn header_is_rs256_association() {
        let (token, _) = mint_with(TEST_PRIVATE_KEY.as_bytes(), 60, "192.168.0.97:3389").unwrap();
        let (header, _) = decode(&token);
        assert_eq!(header.alg, Algorithm::RS256);
        assert_eq!(header.typ.as_deref(), Some("JWT"));
        // 这两个字段缺一个，网关就当普通令牌，验签阶段直接 bad token（§9.3.3 G3）
        assert_eq!(header.cty.as_deref(), Some("ASSOCIATION"));
    }

    #[test]
    fn claims_bind_destination_protocol_and_mode() {
        let (token, ttl) = mint_with(TEST_PRIVATE_KEY.as_bytes(), 120, "192.168.0.97:3389").unwrap();
        assert_eq!(ttl, 120);
        let (_, claims) = decode(&token);
        assert_eq!(claims.dst_hst, "192.168.0.97:3389");
        assert_eq!(claims.jet_ap, JET_PROTOCOL_RDP);
        assert_eq!(claims.jet_cm, JET_CONNECTION_MODE_FORWARD);
        assert_eq!(claims.exp, claims.iat + 120);
        assert_eq!(claims.iat, claims.nbf);
    }

    #[test]
    fn token_is_unique_per_call() {
        // jti / jet_aid 都是新 uuid：同一目标连两次不能是同一张票（防重放）
        let (first, _) = mint_with(TEST_PRIVATE_KEY.as_bytes(), 60, "a:3389").unwrap();
        let (second, _) = mint_with(TEST_PRIVATE_KEY.as_bytes(), 60, "a:3389").unwrap();
        assert_ne!(first, second);
        let (_, one) = decode(&first);
        let (_, two) = decode(&second);
        assert_ne!(one.jti, two.jti);
        assert_ne!(one.jet_aid, two.jet_aid);
    }

    #[test]
    fn empty_destination_is_rejected() {
        let err = mint_with(TEST_PRIVATE_KEY.as_bytes(), 60, "  ").unwrap_err();
        assert!(err.contains("dst_hst"), "错误应说明缺目标地址：{err}");
    }

    #[test]
    fn garbage_key_is_reported_without_leaking_material() {
        let fake = b"-----BEGIN PRIVATE KEY-----\nnot-a-key\n-----END PRIVATE KEY-----\n";
        let err = mint_with(fake, 60, "192.168.0.97:3389").unwrap_err();
        assert!(err.contains("无法解析"), "错误应指出私钥无法解析：{err}");
        assert!(!err.contains("not-a-key"), "错误文本不得回显私钥内容：{err}");
    }
}
