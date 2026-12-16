//! PostgreSQL 数据库连接和初始化模块
//!
//! 提供 PostgreSQL 数据库的连接池管理、连接测试和数据初始化功能
//! 支持读写分离：主库（写）+ 多个从库（读，加权轮询负载均衡）

use anyhow::{Result, anyhow};
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
// `close()`（主动释放独占连接）来自 `Connection` trait，必须显式引入
use sqlx::Connection as _;
use std::net::{IpAddr, ToSocketAddrs};
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

/// 默认 PostgreSQL 数据库名称（始终存在，用于管理操作）
const DEFAULT_POSTGRES_DB: &str = "postgres";

/// 从库副本配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplicaConfig {
    /// 从库主机地址
    pub host: String,
    /// 从库端口
    pub port: u16,
    /// 负载权重（值越大，分配的请求越多）
    pub weight: u32,
    /// 连接池最大连接数
    pub max_connections: u32,
    /// 连接池最小连接数
    #[serde(default = "default_min_connections")]
    pub min_connections: u32,
}

fn default_min_connections() -> u32 {
    1
}

impl Default for ReplicaConfig {
    fn default() -> Self {
        Self {
            host: "localhost".to_string(),
            port: 5432,
            weight: 1,
            max_connections: 10,
            min_connections: 1,
        }
    }
}

/// PostgreSQL 数据库配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostgresConfig {
    /// 数据库主机地址
    pub host: String,
    /// 数据库端口
    pub port: u16,
    /// 数据库名称
    pub database: String,
    /// 用户名
    pub username: String,
    /// 密码
    pub password: String,
    /// 连接池最大连接数
    pub max_connections: u32,
    /// 连接池最小连接数
    pub min_connections: u32,
    /// 连接超时时间（秒）
    pub connect_timeout: u64,
    /// 空闲连接超时时间（秒）
    pub idle_timeout: u64,
    /// 从库副本列表（可选，不配置则读写都走主库）
    #[serde(default)]
    pub read_replicas: Vec<ReplicaConfig>,
}

impl Default for PostgresConfig {
    fn default() -> Self {
        Self {
            host: "localhost".to_string(),
            port: 5432,
            database: "assets_platform".to_string(),
            username: "postgres".to_string(),
            password: "postgres".to_string(),
            max_connections: 10,
            min_connections: 2,
            connect_timeout: 30,
            idle_timeout: 300,
            read_replicas: Vec::new(),
        }
    }
}

/// 解析数字型配置项
///
/// 未配置时用 `default`；配置了但非法则**报错**而不是静默回落——
/// 后者正是「改了 `.env.toml` 却没生效」这类问题难排查的根源。
fn parse_setting<T, F>(get: &F, key: &str, default: T) -> Result<T>
where
    T: FromStr,
    T::Err: std::fmt::Display,
    F: Fn(&str) -> Option<String>,
{
    match get(key) {
        Some(raw) => raw
            .parse::<T>()
            .map_err(|e| anyhow!("Invalid {key}={raw}: {e}")),
        None => Ok(default),
    }
}

impl PostgresConfig {
    /// 从环境变量创建配置
    ///
    /// 连接池参数（`max_connections` / `min_connections` / `connect_timeout` / `idle_timeout`）
    /// 曾只写在 `.env.toml` 而本函数未读取 → 配置静默失效（永远走 `Default`），
    /// 于是把 `connect_timeout` 调大也毫无作用。2026-11-30 起全部可配置。
    pub fn from_env() -> Result<Self> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// 用「键 → 值」查询函数构建配置（便于单测，不触碰进程环境变量）
    ///
    /// 前缀兼容：`PG_*` 优先，缺失时回退 `POSTGRES_*`——`.env.toml` 的 `[postgres]` 段
    /// 会由 `bootstrap::config::apply_table` 同时写入这两套变量。
    pub fn from_lookup<F>(lookup: F) -> Result<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let get = |key: &str| -> Option<String> {
            let legacy = key
                .strip_prefix("PG_")
                .map(|rest| format!("POSTGRES_{rest}"));
            lookup(key)
                .or_else(|| legacy.and_then(|k| lookup(&k)))
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        };

        let host = get("PG_HOST").unwrap_or_else(|| "localhost".to_string());
        let port = parse_setting(&get, "PG_PORT", 5432u16)?;
        let database = get("PG_DATABASE").unwrap_or_else(|| "assets_platform".to_string());
        let username = get("PG_USERNAME").unwrap_or_else(|| "postgres".to_string());
        let password = get("PG_PASSWORD").unwrap_or_else(|| "postgres".to_string());

        let max_connections = parse_setting(&get, "PG_MAX_CONNECTIONS", 10u32)?;
        let min_connections = parse_setting(&get, "PG_MIN_CONNECTIONS", 2u32)?;
        // 注意：sqlx 0.9 的 `acquire_timeout` 是「从池里取一条连接」的总预算（含重试），
        // 不是单次 TCP 建连超时；值过大只会让故障暴露得更晚。
        let connect_timeout = parse_setting(&get, "PG_CONNECT_TIMEOUT", 30u64)?;
        let idle_timeout = parse_setting(&get, "PG_IDLE_TIMEOUT", 300u64)?;

        // 从环境变量读取从库配置（格式：PG_READ_HOSTS="host1:port1:weight1,host2:port2:weight2"）
        let read_replicas = Self::parse_read_replicas(&get);

        Ok(Self {
            host,
            port,
            database,
            username,
            password,
            max_connections,
            min_connections,
            connect_timeout,
            idle_timeout,
            read_replicas,
        })
    }

    /// 从 `get("PG_READ_HOSTS")` 解析从库配置
    fn parse_read_replicas(get: &impl Fn(&str) -> Option<String>) -> Vec<ReplicaConfig> {
        let read_hosts = match get("PG_READ_HOSTS") {
            Some(v) if !v.is_empty() => v,
            _ => return Vec::new(),
        };

        read_hosts
            .split(',')
            .filter_map(|part| {
                let part = part.trim();
                if part.is_empty() {
                    return None;
                }
                let segments: Vec<&str> = part.split(':').collect();
                let host = segments.first()?.to_string();
                let port = segments
                    .get(1)
                    .and_then(|s| s.parse::<u16>().ok())
                    .unwrap_or(5432);
                let weight = segments
                    .get(2)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(1);
                Some(ReplicaConfig {
                    host,
                    port,
                    weight,
                    max_connections: 10,
                    min_connections: 1,
                })
            })
            .collect()
    }

    /// 构建连接字符串
    pub fn connection_string(&self) -> String {
        format!(
            "postgres://{}:{}@{}:{}/{}",
            self.username, self.password, self.host, self.port, self.database
        )
    }

    /// 构建连接选项
    pub fn connect_options(&self) -> Result<PgConnectOptions> {
        self.connect_options_for_host(&self.host, self.port)
    }

    /// 构建指定主机的连接选项
    ///
    /// 若 `host` 是能解析出 IPv4 的主机名（典型：Windows 上的 `localhost`），
    /// 会通过 [`PgConnectOptions::hostaddr`] 固定到该 IPv4 地址：
    /// - Windows 的 `localhost` 优先解析为 `::1`，而 WSL / 仅监听 IPv4 的 PostgreSQL
    ///   在 `::1` 上是黑洞：每建一条连接要先白等约 21s 才回落到 `127.0.0.1`；
    /// - sqlx 0.9 建池时按 `min_connections` **串行**建连，这点延迟足以超过
    ///   `acquire_timeout`（默认 30s），报 `pool timed out while waiting for an open connection`。
    ///
    /// 解析不到 IPv4（IPv6-only 环境 / Unix socket 路径）时不设置 `hostaddr`，行为与旧版一致。
    pub fn connect_options_for_host(&self, host: &str, port: u16) -> Result<PgConnectOptions> {
        let conn_str = format!(
            "postgres://{}:{}@{}:{}/{}",
            self.username, self.password, host, port, self.database
        );
        let options = PgConnectOptions::from_str(&conn_str)
            .map_err(|e| anyhow!("Failed to parse connection string for {}: {}", host, e))?;

        // 注意：此处是一次启动期同步 DNS（仅主机名时发生），随后连接都复用固定 IP。
        Ok(match resolve_ipv4(host, port) {
            Some(ip) => options.hostaddr(ip),
            None => options,
        })
    }
}

/// 把主机名解析成 IPv4 地址（仅当确实能解析出 IPv4 时返回）
///
/// 见 [`PostgresConfig::connect_options_for_host`] 的背景说明（`localhost` → `::1` 黑洞）。
fn resolve_ipv4(host: &str, port: u16) -> Option<IpAddr> {
    // 已是 IP 字面量 / Unix socket 路径 / 空主机名：无需也无法再解析
    if host.is_empty() || host.starts_with('/') || host.parse::<IpAddr>().is_ok() {
        return None;
    }

    (host, port)
        .to_socket_addrs()
        .ok()?
        .find_map(|addr| match addr.ip() {
            IpAddr::V4(v4) => Some(IpAddr::V4(v4)),
            IpAddr::V6(_) => None,
        })
}

/// 创建连接池的辅助函数
///
/// `role` / `host` / `port` 仅用于日志与错误信息：失败时把「连哪个库、池参数多大」
/// 一并打出来，避免只看到一句 `pool timed out` 无从下手。
async fn create_pool(
    config: &PostgresConfig,
    host: &str,
    port: u16,
    role: &str,
    options: PgConnectOptions,
    max_connections: u32,
    min_connections: u32,
) -> Result<PgPool> {
    let target = format!("{host}:{port}/{}", config.database);
    let pool = PgPoolOptions::new()
        .max_connections(max_connections)
        .min_connections(min_connections)
        .acquire_timeout(Duration::from_secs(config.connect_timeout))
        .idle_timeout(Duration::from_secs(config.idle_timeout))
        .connect_with(options)
        .await
        .map_err(|e| {
            let mut message = format!(
                "Failed to create PostgreSQL pool（{role} {target}，min_connections={min_connections}，\
                 acquire_timeout={}s）: {e}",
                config.connect_timeout
            );
            if matches!(e, sqlx::Error::PoolTimedOut) {
                message.push_str(
                    "；排查：① host=localhost 时 Windows 优先解析 ::1，若数据库只监听 IPv4（WSL 等）\
                     请把 host 改成 127.0.0.1 ② 服务端是否可达（用 psql 连该 host/port）\
                     ③ acquire_timeout 是取连接总预算（含重试），过大会延迟故障暴露",
                );
            }
            anyhow!(message)
        })?;

    // 测试连接
    sqlx::query("SELECT 1")
        .fetch_one(&pool)
        .await
        .map_err(|e| anyhow!("PostgreSQL connection test failed（{role} {target}）: {e}"))?;

    tracing::info!(
        role,
        host,
        port,
        database = %config.database,
        max_connections,
        min_connections,
        acquire_timeout = config.connect_timeout,
        "PostgreSQL 连接池已建立"
    );

    Ok(pool)
}

/// 读写分离连接池管理器
///
/// 管理一个主库（写）和多个从库（读，加权轮询负载均衡）
pub struct PgPoolManager {
    /// 主库连接池（写操作）
    write_pool: PgPool,
    /// 从库连接池列表（读操作）
    read_pools: Vec<PgPool>,
    /// 每个从库对应的权重
    read_weights: Vec<u32>,
    /// 总权重
    total_weight: u32,
    /// 轮询计数器
    read_counter: AtomicUsize,
}

impl PgPoolManager {
    /// 创建新的读写分离连接池管理器
    pub async fn new(config: &PostgresConfig) -> Result<Self> {
        // 1. 创建主库连接池
        let write_options = config.connect_options()?;
        let write_pool = create_pool(
            config,
            &config.host,
            config.port,
            "主库",
            write_options,
            config.max_connections,
            config.min_connections,
        )
        .await?;

        // 2. 创建从库连接池
        let mut read_pools = Vec::new();
        let mut read_weights = Vec::new();
        let mut total_weight: u32 = 0;

        for replica in &config.read_replicas {
            let read_options = config.connect_options_for_host(&replica.host, replica.port)?;
            match create_pool(
                config,
                &replica.host,
                replica.port,
                "从库",
                read_options,
                replica.max_connections,
                replica.min_connections,
            )
            .await
            {
                Ok(pool) => {
                    tracing::info!(
                        "已连接到从库: {}:{}, 权重: {}",
                        replica.host,
                        replica.port,
                        replica.weight
                    );
                    read_pools.push(pool);
                    read_weights.push(replica.weight);
                    total_weight += replica.weight;
                }
                Err(e) => {
                    tracing::warn!(
                        "连接从库 {}:{} 失败: {}，将跳过此从库",
                        replica.host,
                        replica.port,
                        e
                    );
                }
            }
        }

        if read_pools.is_empty() && !config.read_replicas.is_empty() {
            tracing::warn!("所有从库连接失败，读操作将回退到主库");
        }

        Ok(Self {
            write_pool,
            read_pools,
            read_weights,
            total_weight,
            read_counter: AtomicUsize::new(0),
        })
    }

    /// 获取写连接池（用于 INSERT / UPDATE / DELETE）
    pub fn write(&self) -> &PgPool {
        &self.write_pool
    }

    /// 获取读连接池（用于 SELECT）
    ///
    /// 如果有从库，使用加权轮询算法选择从库；
    /// 如果没有从库，回退到主库。
    pub fn read(&self) -> &PgPool {
        if self.read_pools.is_empty() {
            return &self.write_pool;
        }

        let count = self.read_counter.fetch_add(1, Ordering::Relaxed);
        let total = self.total_weight as usize;
        let mut pos = count % total;

        for (i, &w) in self.read_weights.iter().enumerate() {
            let weight = w as usize;
            if pos < weight {
                return &self.read_pools[i];
            }
            pos -= weight;
        }

        // 兜底：返回第一个从库
        &self.read_pools[0]
    }

    /// 关闭所有连接池
    pub async fn close(self) {
        self.write_pool.close().await;
        for pool in self.read_pools {
            pool.close().await;
        }
    }
}

/// 全局读写分离连接池管理器
static PG_POOL_MANAGER: OnceLock<RwLock<Option<PgPoolManager>>> = OnceLock::new();

// ======================== 租户缓存（DashMap） ========================

/// 租户 ID → schema_name 缓存（应用启动时预加载，运行时惰性填充）
static SCHEMA_CACHE: OnceLock<DashMap<i64, String>> = OnceLock::new();

/// 用户 ID → 当前选中租户 ID 缓存（登录/切换时更新）
static USER_TENANT_CACHE: OnceLock<DashMap<i64, i64>> = OnceLock::new();

/// 获取 schema 缓存实例
pub fn get_schema_cache() -> &'static DashMap<i64, String> {
    SCHEMA_CACHE.get_or_init(|| DashMap::new())
}

/// 获取用户租户缓存实例
pub fn get_user_tenant_cache() -> &'static DashMap<i64, i64> {
    USER_TENANT_CACHE.get_or_init(|| DashMap::new())
}

/// 根据租户ID获取 schema 名称（先查缓存，未命中则查DB）
pub async fn get_schema_by_tenant_id(pool: &PgPool, tenant_id: i64) -> Result<String, String> {
    let cache = get_schema_cache();
    if let Some(schema) = cache.get(&tenant_id) {
        return Ok(schema.clone());
    }
    // 缓存未命中，查数据库
    let schema = sqlx::query_scalar::<_, String>(
        "SELECT schema_name FROM public.sys_tenant WHERE id = $1 AND enable = true",
    )
    .bind(tenant_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("查询租户 schema 失败: {}", e))?
    .ok_or_else(|| "租户不存在或已禁用".to_string())?;
    // 写入缓存
    cache.insert(tenant_id, schema.clone());
    Ok(schema)
}

/// 预加载 SCHEMA_CACHE（应用启动时调用）
pub async fn preload_schema_cache(pool: &PgPool) -> Result<()> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, schema_name FROM public.sys_tenant WHERE enable = true AND schema_name IS NOT NULL"
    )
    .fetch_all(pool)
    .await
    .map_err(|e| anyhow!("预加载 schema 缓存失败: {}", e))?;
    let cache = get_schema_cache();
    for (id, schema) in &rows {
        cache.insert(*id, schema.clone());
    }
    tracing::info!("预加载 {} 个租户 schema 到缓存", rows.len());
    Ok(())
}

/// 确保目标数据库存在；返回 **true 表示本次启动前库不存在（= 首次初始化）**。
///
/// 该函数会先连接到默认的 `postgres` 数据库，查询系统表 `pg_database` 判断目标库是否存在，
/// 不存在则执行 `CREATE DATABASE` 创建它。需要 PostgreSQL 用户拥有 `CREATEDB` 权限。
///
/// 多实例并发首启时，另一实例可能已经建好库（`42P04 duplicate_database`），
/// 这种情况按"库不存在→本次需要初始化"处理，交给 advisory lock + 幂等 DDL 去串行化。
pub async fn ensure_database_exists(config: &PostgresConfig) -> Result<bool> {
    // 使用默认的 postgres 数据库进行管理操作
    let admin_config = PostgresConfig {
        database: DEFAULT_POSTGRES_DB.to_string(),
        max_connections: 2,
        min_connections: 1,
        read_replicas: Vec::new(),
        ..config.clone()
    };

    // 复用 connect_options（含 IPv4 优选），避免 Windows 上 localhost 先撞 ::1 黑洞
    let admin_options = admin_config
        .connect_options()
        .map_err(|e| anyhow!("无法解析管理连接字符串: {e}"))?;

    // 创建临时连接池连接到默认 postgres 数据库
    let admin_pool = PgPoolOptions::new()
        .max_connections(2)
        .min_connections(1)
        .acquire_timeout(Duration::from_secs(config.connect_timeout))
        .connect_with(admin_options)
        .await
        .map_err(|e| {
            anyhow!(
                "无法连接到 PostgreSQL 服务器（默认 postgres 数据库）: {}",
                e
            )
        })?;

    // 检查目标数据库是否存在（系统表 pg_database）
    let db_exists: bool = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM pg_database WHERE datname = $1)",
    )
    .bind(&config.database)
    .fetch_one(&admin_pool)
    .await
    .map_err(|e| anyhow!("检查数据库是否存在时出错: {}", e))?;

    if !db_exists {
        tracing::info!("数据库 '{}' 不存在，正在自动创建...", config.database);

        // CREATE DATABASE 不能使用参数化查询，需要对数据库名进行安全处理
        let create_sql = format!(
            "CREATE DATABASE \"{}\"",
            config
                .database
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                .collect::<String>()
        );

        let created = sqlx::query(sqlx::AssertSqlSafe(create_sql))
            .execute(&admin_pool)
            .await;

        match created {
            Ok(_) => tracing::info!("数据库 '{}' 创建成功！", config.database),
            Err(error) => {
                // 42P04 = duplicate_database：多实例并发首启，另一个实例刚建好
                let duplicated = error
                    .as_database_error()
                    .and_then(|db_error| db_error.code())
                    .is_some_and(|code| code == "42P04");
                if duplicated {
                    tracing::info!(
                        "数据库 '{}' 已被其它实例创建，按首次初始化继续",
                        config.database
                    );
                } else {
                    return Err(anyhow!(
                        "自动创建数据库 '{}' 失败: {}。\n\
                         请手动创建数据库：\n\
                         1. 打开 PostgreSQL 命令行或 pgAdmin\n\
                         2. 执行: CREATE DATABASE \"{}\";\n\
                         3. 然后重新启动应用",
                        config.database,
                        error,
                        config.database
                    ));
                }
            }
        }
    } else {
        tracing::info!("数据库 '{}' 已存在，跳过创建。", config.database);
    }

    // 关闭管理连接池
    admin_pool.close().await;
    Ok(!db_exists)
}

/// 初始化全局读写分离连接池。
///
/// 注意：**不再负责建库**。库的存在性判断与自动创建统一放在
/// [`init_postgres_database`] 的第 0 步（[`ensure_database_exists`]），
/// 这样"库是新建还是已存在"的结论才能用来决定是否执行初始化数据。
#[allow(dead_code)]
pub async fn init_postgres_pool(config: PostgresConfig) -> Result<()> {
    // 1. 创建读写分离连接池管理器（目标库已由调用方确保存在）
    let manager = PgPoolManager::new(&config).await?;

    let replica_count = config.read_replicas.len();
    if replica_count > 0 {
        tracing::info!(
            "读写分离已启用: 1个主库 + {}个从库（加权轮询）",
            replica_count
        );
    } else {
        tracing::info!("未配置从库，读写均使用主库");
    }

    PG_POOL_MANAGER.get_or_init(|| RwLock::new(Some(manager)));
    Ok(())
}

/// 从环境变量初始化全局 PostgreSQL 连接池
#[allow(dead_code)]
pub async fn init_postgres_pool_from_env() -> Result<()> {
    let config = PostgresConfig::from_env()?;
    init_postgres_pool(config).await
}

/// 获取写连接池（用于 INSERT / UPDATE / DELETE）
#[allow(dead_code)]
pub fn get_write_pool() -> Result<PgPool> {
    let guard = PG_POOL_MANAGER
        .get()
        .ok_or_else(|| anyhow!("PostgreSQL pool manager not initialized"))?
        .read()
        .map_err(|_| anyhow!("Failed to acquire read lock on PostgreSQL pool manager"))?;

    match guard.as_ref() {
        Some(manager) => Ok(manager.write().clone()),
        None => Err(anyhow!("PostgreSQL pool manager is None")),
    }
}

/// 获取读连接池（用于 SELECT）
///
/// 如果有从库，使用加权轮询算法选择从库；
/// 如果没有从库，回退到主库。
#[allow(dead_code)]
pub fn get_read_pool() -> Result<PgPool> {
    let guard = PG_POOL_MANAGER
        .get()
        .ok_or_else(|| anyhow!("PostgreSQL pool manager not initialized"))?
        .read()
        .map_err(|_| anyhow!("Failed to acquire read lock on PostgreSQL pool manager"))?;

    match guard.as_ref() {
        Some(manager) => Ok(manager.read().clone()),
        None => Err(anyhow!("PostgreSQL pool manager is None")),
    }
}

/// 获取全局 PostgreSQL 连接池（兼容旧接口，内部调用 get_write_pool）
#[allow(dead_code)]
pub fn get_postgres_pool() -> Result<PgPool> {
    get_write_pool()
}

/// 检查全局 PostgreSQL 连接池是否已初始化
#[allow(dead_code)]
pub fn is_postgres_pool_initialized() -> bool {
    PG_POOL_MANAGER.get().is_some()
}

/// 关闭全局 PostgreSQL 连接池
#[allow(dead_code)]
pub async fn close_postgres_pool() {
    if let Some(lock) = PG_POOL_MANAGER.get() {
        let manager_opt = lock.write().unwrap().take();
        if let Some(manager) = manager_opt {
            manager.close().await;
        }
    }
}

/// 测试 PostgreSQL 连接
#[allow(dead_code)]
pub async fn test_postgres_connection(config: &PostgresConfig) -> Result<()> {
    let options = config.connect_options()?;

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(config.connect_timeout))
        .connect_with(options)
        .await
        .map_err(|e| anyhow!("Failed to connect to PostgreSQL: {}", e))?;

    // 测试连接
    sqlx::query("SELECT 1")
        .fetch_one(&pool)
        .await
        .map_err(|e| anyhow!("PostgreSQL connection test failed: {}", e))?;

    pool.close().await;
    Ok(())
}

/// 按分号分割 SQL 语句，但跳过 $$...$$ 和 $tag$...$tag$ 内部的 semicolon
fn split_sql_statements(sql: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut in_dollar_quote = false;
    let mut dollar_tag = String::new();
    let chars: Vec<char> = sql.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        if !in_dollar_quote && i + 1 < len && chars[i] == '-' && chars[i + 1] == '-' {
            // 行注释：跳过到行尾
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            current.push('\n');
            i += 1;
            continue;
        }

        if !in_dollar_quote && chars[i] == '\'' {
            // 字符串字面量：跳过到匹配的 '
            current.push(chars[i]);
            i += 1;
            while i < len {
                current.push(chars[i]);
                if chars[i] == '\'' && (i + 1 >= len || chars[i + 1] != '\'') {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        if chars[i] == '$' {
            // 检查是否开始/结束 dollar-quoting
            let mut j = i + 1;
            let mut tag = String::new();
            let mut is_dollar_start = false;
            while j < len && (chars[j].is_alphanumeric() || chars[j] == '_') {
                tag.push(chars[j]);
                j += 1;
            }
            if j < len && chars[j] == '$' {
                is_dollar_start = true;
                j += 1;
            }
            if is_dollar_start {
                // 把整个 $tag$ 或 $$ 加到输出中
                let dollar_quote = if tag.is_empty() {
                    "$$".to_string()
                } else {
                    format!("${}$", tag)
                };
                current.push_str(&dollar_quote);

                if !in_dollar_quote {
                    // 开始 dollar-quoting
                    in_dollar_quote = true;
                    dollar_tag = tag.clone();
                    i = j;
                    continue;
                } else if tag == dollar_tag {
                    // 结束 dollar-quoting
                    in_dollar_quote = false;
                    dollar_tag.clear();
                    i = j;
                    continue;
                }
            }
        }

        if !in_dollar_quote && chars[i] == ';' {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                statements.push(current.trim().to_string());
            }
            current = String::new();
            i += 1;
            continue;
        }

        current.push(chars[i]);
        i += 1;
    }

    let trimmed = current.trim();
    if !trimmed.is_empty() {
        statements.push(trimmed.to_string());
    }

    statements
}

/// 迁移互斥锁的 advisory lock key（设计文档附录 D.2）
///
/// 多实例同时启动时用它把「建表 + 迁移」串行化，取值为 ASCII `GWMIGRAT`
/// 的 8 字节，与网关侧清理选主锁（`gateway::worker::CLEANUP_LOCK_KEY`）不同 key。
pub const MIGRATION_LOCK_KEY: i64 = 0x4757_4D49_4752_4154;

/// 执行 SQL 文件内容（通过 include_str! 编译时嵌入）
///
/// 整个文件在**单个事务**中执行：任一语句失败则回滚本文件的全部改动，
/// 不会留下"半个文件已生效"的中间状态；是否中断整体初始化由调用方决定。
async fn execute_sql_content(pool: &PgPool, sql: &str, label: &str) -> Result<()> {
    let statements = split_sql_statements(sql);

    let mut tx = pool
        .begin()
        .await
        .map_err(|e| anyhow!("开启事务失败（{}）: {}", label, e))?;

    for (i, sql_to_execute) in statements.iter().enumerate() {
        // 跳过纯注释行
        let mut lines = sql_to_execute.lines();
        let first_content = lines.find(|line| {
            let l = line.trim();
            !l.is_empty() && !l.starts_with("--")
        });
        if first_content.is_none() {
            continue;
        }

        sqlx::query(sqlx::AssertSqlSafe(sql_to_execute.to_string()))
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                anyhow!(
                    "Failed to execute SQL statement {}#{}: {}\nSQL: {}",
                    label,
                    i,
                    e,
                    &sql_to_execute[..std::cmp::min(sql_to_execute.len(), 200)]
                )
            })?;
    }

    tx.commit()
        .await
        .map_err(|e| anyhow!("提交事务失败（{}）: {}", label, e))?;

    tracing::info!(
        "SQL 文件 '{}' 执行成功: {} statements",
        label,
        statements.len()
    );
    Ok(())
}

/// 执行带 {schema} 占位符的 SQL 文件内容
async fn execute_sql_content_with_schema(
    pool: &PgPool,
    sql: &str,
    schema: &str,
    label: &str,
) -> Result<()> {
    let replaced = sql.replace("{schema}", schema);
    execute_sql_content(pool, &replaced, label).await
}

/// 初始化 public schema 表结构
#[allow(dead_code)]
pub async fn init_public_tables(pool: &PgPool) -> Result<()> {
    let sql = include_str!("sql/public_tables.sql");
    execute_sql_content(pool, sql, "public_tables").await
}

/// 执行 public schema 迁移脚本（补充旧表缺失列）
#[allow(dead_code)]
pub async fn migrate_public_tables(pool: &PgPool) -> Result<()> {
    let sql = include_str!("sql/public_migration.sql");
    execute_sql_content(pool, sql, "public_migration").await
}

/// 初始化网关多实例协调表（设计文档附录 D.2）
///
/// 四张表分别承担：worker id 租约、SSE 一次性票据、SSE 事件日志（Last-Event-ID
/// 续传）、跨实例限流计数。全部 `IF NOT EXISTS`，重复执行安全。
///
/// 依赖 PostgreSQL 的 `LISTEN/NOTIFY` 与 advisory lock，因此**不需要**Redis：
/// 唯一硬依赖仍是本进程本就必需的 PostgreSQL。
pub async fn migrate_gateway_tables(pool: &PgPool) -> Result<()> {
    let sql = include_str!("sql/gateway_migration.sql");
    execute_sql_content(pool, sql, "gateway_migration").await
}

/// 初始化租户 schema 表结构
#[allow(dead_code)]
pub async fn init_tenant_tables(pool: &PgPool, schema: &str) -> Result<()> {
    let sql = include_str!("sql/tenant_tables.sql");
    execute_sql_content_with_schema(pool, sql, schema, "tenant_tables").await?;
    // 工作流引擎（bpmninja + adk-graph）相关表随租户表一起初始化，保证新租户开箱可用
    migrate_tenant_workflow_tables(pool, schema).await?;
    // 运维采集（Docker / Swarm / K8s）连接配置与资源桥表随租户表一起初始化
    migrate_tenant_ops_tables(pool, schema).await?;
    // 运维终端（SSH 主机配置 + 会话审计）随租户表一起初始化
    migrate_tenant_terminal_tables(pool, schema).await?;
    // 异步任务队列进度表（task_ticket）随租户表一起初始化
    migrate_tenant_task_queue_tables(pool, schema).await?;
    // MCP 资产治理表（mcp_*）随租户表一起初始化；依赖 task_ticket 的 ref_id 增量列，
    // 因此必须排在 task_queue 迁移之后
    migrate_tenant_mcp_tables(pool, schema).await?;
    // SCADA 组态模块表（独立模块）随租户表一起初始化
    migrate_tenant_scada_tables(pool, schema).await
}

/// 迁移单个租户的异步任务队列进度表（幂等，可重复执行）
///
/// `apalis` 自己的表在 `apalis` schema（全局），本脚本只建业务进度表 `task_ticket`。
#[allow(dead_code)]
pub async fn migrate_tenant_task_queue_tables(pool: &PgPool, schema: &str) -> Result<()> {
    let sql = include_str!("sql/task_queue_migration.sql");
    execute_sql_content_with_schema(pool, sql, schema, "task_queue_migration").await
}

/// 迁移所有已启用租户的异步任务队列进度表（应用启动时调用）
#[allow(dead_code)]
pub async fn migrate_all_tenant_task_queue_tables(pool: &PgPool) -> Result<()> {
    let schemas: Vec<String> = sqlx::query_scalar::<_, String>(
        "SELECT schema_name FROM public.sys_tenant WHERE enable = true AND schema_name IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| anyhow!("读取租户 schema 列表失败: {}", e))?;

    for schema in schemas {
        if let Err(e) = migrate_tenant_task_queue_tables(pool, &schema).await {
            // 单个租户迁移失败不阻断启动流程，只记录告警
            tracing::warn!("租户 '{}' 任务进度表迁移失败: {}", schema, e);
        } else {
            tracing::info!("租户 '{}' 任务进度表迁移完成", schema);
        }
    }
    Ok(())
}

/// 迁移单个租户的 MCP 资产治理表（幂等，可重复执行）
///
/// 六张业务表 + `task_ticket.ref_id` 增量列；必须在 `task_queue_migration`
/// 之后执行（否则 `COMMENT ON COLUMN ...task_ticket.ref_id` 会因表不存在失败）。
#[allow(dead_code)]
pub async fn migrate_tenant_mcp_tables(pool: &PgPool, schema: &str) -> Result<()> {
    let sql = include_str!("sql/mcp_module_migration.sql");
    execute_sql_content_with_schema(pool, sql, schema, "mcp_module_migration").await
}

/// 迁移所有已启用租户的 MCP 资产治理表（应用启动时调用）
#[allow(dead_code)]
pub async fn migrate_all_tenant_mcp_tables(pool: &PgPool) -> Result<()> {
    let schemas: Vec<String> = sqlx::query_scalar::<_, String>(
        "SELECT schema_name FROM public.sys_tenant WHERE enable = true AND schema_name IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| anyhow!("读取租户 schema 列表失败: {}", e))?;

    for schema in schemas {
        if let Err(e) = migrate_tenant_mcp_tables(pool, &schema).await {
            // 单个租户迁移失败不阻断启动流程，只记录告警
            tracing::warn!("租户 '{}' MCP 治理表迁移失败: {}", schema, e);
        } else {
            tracing::info!("租户 '{}' MCP 治理表迁移完成", schema);
        }
    }
    Ok(())
}

/// 迁移单个租户的 SCADA 组态模块表（幂等，可重复执行）
#[allow(dead_code)]
pub async fn migrate_tenant_scada_tables(pool: &PgPool, schema: &str) -> Result<()> {
    let sql = include_str!("sql/tenant_scada_migration.sql");
    execute_sql_content_with_schema(pool, sql, schema, "tenant_scada_migration").await
}

/// 迁移所有已启用租户的 SCADA 组态模块表（应用启动时调用）
#[allow(dead_code)]
pub async fn migrate_all_tenant_scada_tables(pool: &PgPool) -> Result<()> {
    let schemas: Vec<String> = sqlx::query_scalar::<_, String>(
        "SELECT schema_name FROM public.sys_tenant WHERE enable = true AND schema_name IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| anyhow!("读取租户 schema 列表失败: {}", e))?;

    for schema in schemas {
        if let Err(e) = migrate_tenant_scada_tables(pool, &schema).await {
            tracing::warn!("租户 '{}' SCADA 组态表迁移失败: {}", schema, e);
        } else {
            tracing::info!("租户 '{}' SCADA 组态表迁移完成", schema);
        }
    }
    Ok(())
}

/// 迁移单个租户的工作流引擎表（幂等，可重复执行）
#[allow(dead_code)]
pub async fn migrate_tenant_workflow_tables(pool: &PgPool, schema: &str) -> Result<()> {
    let sql = include_str!("sql/tenant_workflow_migration.sql");
    execute_sql_content_with_schema(pool, sql, schema, "tenant_workflow_migration").await
}

/// 迁移所有已启用租户的工作流引擎表（应用启动时调用）
#[allow(dead_code)]
pub async fn migrate_all_tenant_workflow_tables(pool: &PgPool) -> Result<()> {
    let schemas: Vec<String> = sqlx::query_scalar::<_, String>(
        "SELECT schema_name FROM public.sys_tenant WHERE enable = true AND schema_name IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| anyhow!("读取租户 schema 列表失败: {}", e))?;

    for schema in schemas {
        if let Err(e) = migrate_tenant_workflow_tables(pool, &schema).await {
            // 单个租户迁移失败不阻断启动流程，只记录告警
            tracing::warn!("租户 '{}' 工作流表迁移失败: {}", schema, e);
        } else {
            tracing::info!("租户 '{}' 工作流表迁移完成", schema);
        }
    }
    Ok(())
}

/// 迁移单个租户的运维采集表（幂等，可重复执行）
#[allow(dead_code)]
pub async fn migrate_tenant_ops_tables(pool: &PgPool, schema: &str) -> Result<()> {
    let sql = include_str!("sql/ops_module_migration.sql");
    execute_sql_content_with_schema(pool, sql, schema, "ops_module_migration").await
}

/// 迁移所有已启用租户的运维采集表（应用启动时调用）
#[allow(dead_code)]
pub async fn migrate_all_tenant_ops_tables(pool: &PgPool) -> Result<()> {
    let schemas: Vec<String> = sqlx::query_scalar::<_, String>(
        "SELECT schema_name FROM public.sys_tenant WHERE enable = true AND schema_name IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| anyhow!("读取租户 schema 列表失败: {}", e))?;

    for schema in schemas {
        if let Err(e) = migrate_tenant_ops_tables(pool, &schema).await {
            // 单个租户迁移失败不阻断启动流程，只记录告警
            tracing::warn!("租户 '{}' 运维采集表迁移失败: {}", schema, e);
        } else {
            tracing::info!("租户 '{}' 运维采集表迁移完成", schema);
        }
    }
    Ok(())
}

/// 迁移单个租户的运维终端表（幂等，可重复执行）
#[allow(dead_code)]
pub async fn migrate_tenant_terminal_tables(pool: &PgPool, schema: &str) -> Result<()> {
    let sql = include_str!("sql/terminal_module_migration.sql");
    execute_sql_content_with_schema(pool, sql, schema, "terminal_module_migration").await
}

/// 迁移所有已启用租户的运维终端表（应用启动时调用）
#[allow(dead_code)]
pub async fn migrate_all_tenant_terminal_tables(pool: &PgPool) -> Result<()> {
    let schemas: Vec<String> = sqlx::query_scalar::<_, String>(
        "SELECT schema_name FROM public.sys_tenant WHERE enable = true AND schema_name IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| anyhow!("读取租户 schema 列表失败: {}", e))?;

    for schema in schemas {
        if let Err(e) = migrate_tenant_terminal_tables(pool, &schema).await {
            // 单个租户迁移失败不阻断启动流程，只记录告警
            tracing::warn!("租户 '{}' 运维终端表迁移失败: {}", schema, e);
        } else {
            tracing::info!("租户 '{}' 运维终端表迁移完成", schema);
        }
    }
    Ok(())
}

/// 初始化 public schema 默认数据（租户、菜单等）
#[allow(dead_code)]
pub async fn init_public_default_data(pool: &PgPool) -> Result<()> {
    let sql = include_str!("sql/public_initial_data.sql");
    execute_sql_content(pool, sql, "public_initial_data").await
}

/// 初始化租户 schema 默认数据（角色、部门等）
#[allow(dead_code)]
pub async fn init_tenant_default_data(pool: &PgPool, schema: &str) -> Result<()> {
    let sql = include_str!("sql/tenant_initial_data.sql");
    execute_sql_content_with_schema(pool, sql, schema, "tenant_initial_data").await
}

/// 初始化知识库模块 public 表
#[allow(dead_code)]
pub async fn init_knowledge_module_public(pool: &PgPool) -> Result<()> {
    let sql = include_str!("sql/knowledge_module_migration.sql");
    // 只执行 public 部分（一、三、四）
    // 按分号分割后，识别不含 {schema} 的语句执行
    let mut buffer = String::new();
    let mut in_tenant_section = false;

    for line in sql.lines() {
        let trimmed = line.trim();

        // 检测进入租户级表部分（二、{schema} 租户级表）
        if trimmed.contains("二、{schema} 租户级表") {
            in_tenant_section = true;
        }

        if in_tenant_section {
            continue; // 跳过租户级表
        }

        buffer.push_str(line);
        buffer.push('\n');
    }

    execute_sql_content(pool, &buffer, "knowledge_module_public").await
}

/// 创建默认管理员账号（密码用 argon2 加密）
#[allow(dead_code)]
pub async fn init_default_admin(pool: &PgPool) -> Result<()> {
    use argon2::{Argon2, PasswordHasher};

    // 检查是否已存在 admin 用户
    let exists: bool = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM public.sys_user WHERE username = 'admin')",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| anyhow!("检查 admin 用户是否存在时出错: {}", e))?;

    if exists {
        tracing::info!("admin 用户已存在，跳过创建");
        return Ok(());
    }

    // 从环境变量读取密码，默认 admin123
    let password =
        std::env::var("DEFAULT_ADMIN_PASSWORD").unwrap_or_else(|_| "admin123".to_string());

    // argon2 加密（盐由 argon2 内部经 getrandom 生成 16 字节随机值）
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes())
        .map_err(|e| anyhow!("密码加密失败: {}", e))?
        .to_string();

    // 插入 admin 用户（超级管理员）
    sqlx::query(
        r#"
        INSERT INTO public.sys_user (id, username, passwd, real_name, is_super_admin, tenant_id, created_at)
        VALUES (1, 'admin', $1, '超级管理员', true, NULL, NOW())
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(&hash)
    .execute(pool)
    .await
    .map_err(|e| anyhow!("创建 admin 用户失败: {}", e))?;

    tracing::info!("默认管理员账号创建成功（用户名: admin）");
    Ok(())
}

/// 执行单个初始化步骤：失败时只记录告警并登记，不中断后续步骤。
///
/// 数据库初始化各步骤之间基本独立（建表 / 种子数据 / 迁移），
/// 之前任一步失败就 `?` 直接返回，会导致后续所有步骤静默跳过
/// （例如 public 默认数据失败 → 租户种子数据一条都不写入）。
async fn run_init_step(
    failures: &mut Vec<String>,
    name: &str,
    step: impl std::future::Future<Output = Result<()>>,
) -> bool {
    match step.await {
        Ok(()) => {
            tracing::info!("初始化步骤「{}」完成", name);
            true
        }
        Err(e) => {
            tracing::warn!("初始化步骤「{}」失败，已跳过并继续后续步骤: {:#}", name, e);
            failures.push(name.to_string());
            false
        }
    }
}

/// 获取迁移互斥锁（会话级 advisory lock，独占连接）
///
/// 用 `acquire().detach()` 而不是事务级锁（`pg_advisory_xact_lock`）：
/// 现有初始化函数全部是 `&PgPool` 的多语句 DDL，无法整体套进一个事务。
/// 连接在提前返回或 panic 时 drop 即由 PostgreSQL 自动释放，不会把锁带回连接池。
///
/// 获取失败（例如等待超过 `lock_timeout`）时只告警并返回 `None`：所有迁移脚本
/// 都是幂等的，最坏情况是并发执行同一批 `IF NOT EXISTS` 语句。
async fn acquire_migration_lock(pool: &PgPool) -> Option<sqlx::PgConnection> {
    let mut conn = match pool.acquire().await {
        Ok(conn) => conn.detach(),
        Err(e) => {
            tracing::warn!("获取迁移锁连接失败（跳过串行化，幂等 DDL 仍安全）: {}", e);
            return None;
        }
    };

    // lock_timeout 只作用于本连接：第二个实例最多等 300s 而不是无限阻塞
    if let Err(e) = sqlx::query("SET lock_timeout TO '300s'")
        .execute(&mut conn)
        .await
    {
        tracing::warn!("设置迁移锁 lock_timeout 失败: {}", e);
    }

    let started = std::time::Instant::now();
    match sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(MIGRATION_LOCK_KEY)
        .execute(&mut conn)
        .await
    {
        Ok(_) => {
            tracing::info!(
                "已获取数据库迁移互斥锁（等待 {:?}，key={}）",
                started.elapsed(),
                MIGRATION_LOCK_KEY
            );
            Some(conn)
        }
        Err(e) => {
            tracing::warn!("获取数据库迁移互斥锁失败（继续执行）: {}", e);
            let _ = conn.close().await;
            None
        }
    }
}

/// 释放迁移互斥锁并关闭独占连接
async fn release_migration_lock(lock: &mut Option<sqlx::PgConnection>) {
    if let Some(mut conn) = lock.take() {
        if let Err(e) = sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(MIGRATION_LOCK_KEY)
            .execute(&mut conn)
            .await
        {
            tracing::warn!("释放数据库迁移互斥锁失败（连接关闭时自动释放）: {}", e);
        }
        let _ = conn.close().await;
    }
}

/// 完整的 PostgreSQL 数据库初始化（多租户 schema 模式）
///
/// 除连接池与 public schema 创建外，其余步骤均独立容错：
/// 单步失败只登记到 failures 并继续，最后统一汇总返回，
/// 避免一条种子数据语句失败导致整条初始化链静默跳过。
/// 是否应执行「全量初始化」（建表 + 迁移 + 种子）。
///
/// 规则（2026-12-09 用户确认）：
/// - 库不存在（本次由 [`ensure_database_exists`] 新建）→ 初始化；
/// - 库已存在且核心表 `public.sys_user` 存在 → **跳过**（避免每次启动重跑初始化数据）；
/// - 库已存在但缺核心表（手工建的裸库）→ 仍初始化；
/// - `force`（`PG_INIT_ON_EXISTING=true`）→ 强制初始化。
fn should_run_init(created: bool, core_table_exists: bool, force: bool) -> bool {
    force || created || !core_table_exists
}

/// `PG_INIT_ON_EXISTING=true` 时，即使库已存在也执行全量初始化（升级 / 应急用）
fn init_on_existing() -> bool {
    std::env::var("PG_INIT_ON_EXISTING")
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "true" | "1" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

#[allow(dead_code)]
pub async fn init_postgres_database(config: PostgresConfig) -> Result<()> {
    // 0. 库存在性守卫：查系统表 pg_database；不存在则建库（= 首次初始化）
    let database_name = config.database.clone();
    let created = ensure_database_exists(&config).await?;

    // 1. 初始化连接池（建库已在第 0 步完成）
    init_postgres_pool(config).await?;

    // 获取写连接池
    let pool = get_write_pool()?;

    // 2. 判定是否需要初始化：库已存在且核心表齐全 → 直接返回，不跑任何建表 / 迁移 / 种子
    let core_table_exists: bool =
        sqlx::query_scalar::<_, bool>("SELECT to_regclass('public.sys_user') IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap_or(false);
    let force = init_on_existing();
    if !should_run_init(created, core_table_exists, force) {
        tracing::info!(
            "数据库 '{}' 已存在且核心表齐全（public.sys_user），跳过初始化（建表/迁移/种子均未执行）；\
             如需强制初始化请设置 PG_INIT_ON_EXISTING=true",
            database_name
        );
        // 仍预热「租户 id → schema」缓存（只读查询，不写任何数据），
        // 保证跳过初始化后多租户路由与之前一致。
        if let Err(error) = preload_schema_cache(&pool).await {
            tracing::warn!("跳过初始化时预热 schema 缓存失败: {:#}", error);
        }
        return Ok(());
    }
    if force && !created {
        tracing::warn!(
            "PG_INIT_ON_EXISTING=true，已存在的库 '{}' 仍将执行全量初始化",
            database_name
        );
    } else if !created && !core_table_exists {
        tracing::warn!(
            "数据库 '{}' 已存在但缺少核心表（public.sys_user），按空库执行全量初始化",
            database_name
        );
    } else {
        tracing::info!("数据库 '{}' 为本次新建，开始全量初始化", database_name);
    }

    // 3. 确保 public schema 存在（失败则后续步骤全部无意义，直接返回错误）
    tracing::info!("正在确保 public schema 存在...");
    sqlx::query("CREATE SCHEMA IF NOT EXISTS public")
        .execute(&pool)
        .await
        .map_err(|e| anyhow!("创建 public schema 失败: {}", e))?;

    // 失败步骤登记表，供末尾汇总
    let mut failures: Vec<String> = Vec::new();

    // 2.5 迁移串行化（附录 D.2）：多实例同时启动时只允许一个实例执行业务 DDL
    let mut migration_lock = acquire_migration_lock(&pool).await;

    // 3. 初始化 public schema 表结构
    tracing::info!("正在初始化 public schema 表结构...");
    run_init_step(&mut failures, "public 表结构", init_public_tables(&pool)).await;

    // 4. 执行 public schema 迁移脚本（补充旧表缺失列）
    tracing::info!("正在执行 public schema 迁移脚本...");
    run_init_step(
        &mut failures,
        "public 迁移脚本",
        migrate_public_tables(&pool),
    )
    .await;

    // 5. 初始化 public schema 默认数据（租户、菜单）
    tracing::info!("正在初始化 public schema 默认数据...");
    run_init_step(
        &mut failures,
        "public 默认数据（租户/菜单）",
        init_public_default_data(&pool),
    )
    .await;

    // 6. 创建默认管理员账号
    tracing::info!("正在创建默认管理员账号...");
    run_init_step(&mut failures, "默认管理员账号", init_default_admin(&pool)).await;

    // 7. 读取默认租户 schema 名称（失败时回退到 single，保证后续步骤仍可执行）
    let schema: String = match sqlx::query_scalar::<_, String>(
        "SELECT schema_name FROM public.sys_tenant WHERE id = 1 AND enable = true",
    )
    .fetch_optional(&pool)
    .await
    {
        Ok(Some(schema)) => schema,
        Ok(None) => {
            tracing::warn!("未找到默认租户（id=1），回退使用 schema 'single'");
            failures.push("读取默认租户 schema".to_string());
            "single".to_string()
        }
        Err(e) => {
            tracing::warn!("读取默认租户 schema 失败: {:#}，回退使用 'single'", e);
            failures.push("读取默认租户 schema".to_string());
            "single".to_string()
        }
    };

    tracing::info!("默认租户 schema: {}", schema);

    // 8. 创建租户 schema（如果不存在）
    tracing::info!("正在创建租户 schema '{}'...", schema);
    if let Err(e) = sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE SCHEMA IF NOT EXISTS {}",
        schema
    )))
    .execute(&pool)
    .await
    {
        tracing::warn!("创建 schema '{}' 失败: {:#}", schema, e);
        failures.push(format!("创建租户 schema '{}'", schema));
    }

    // 9. 安装 pgvector 扩展（document_chunk 表使用 vector 类型，需在 init_tenant_tables 之前）
    tracing::info!("正在安装 pgvector 扩展...");
    if let Err(e) = sqlx::query("CREATE EXTENSION IF NOT EXISTS vector")
        .execute(&pool)
        .await
    {
        tracing::warn!("安装 pgvector 扩展失败: {:#}", e);
        failures.push("pgvector 扩展".to_string());
    }

    // 10. 初始化租户 schema 表结构
    tracing::info!("正在初始化租户 '{}' 表结构...", schema);
    run_init_step(
        &mut failures,
        "租户表结构",
        init_tenant_tables(&pool, &schema),
    )
    .await;

    // 11. 初始化租户 schema 默认数据
    tracing::info!("正在初始化租户 '{}' 默认数据...", schema);
    run_init_step(
        &mut failures,
        "租户默认数据（资产分类等）",
        init_tenant_default_data(&pool, &schema),
    )
    .await;

    // 11.1 迁移其余租户的工作流引擎表（默认租户已在 init_tenant_tables 中完成）
    tracing::info!("正在迁移租户工作流引擎表...");
    run_init_step(
        &mut failures,
        "其余租户工作流表迁移",
        migrate_all_tenant_workflow_tables(&pool),
    )
    .await;

    // 11.2 迁移其余租户的运维采集表（默认租户已在 init_tenant_tables 中完成）
    tracing::info!("正在迁移租户运维采集表...");
    run_init_step(
        &mut failures,
        "其余租户运维采集表迁移",
        migrate_all_tenant_ops_tables(&pool),
    )
    .await;

    // 11.3 迁移其余租户的运维终端表（默认租户已在 init_tenant_tables 中完成）
    tracing::info!("正在迁移租户运维终端表...");
    run_init_step(
        &mut failures,
        "其余租户运维终端表迁移",
        migrate_all_tenant_terminal_tables(&pool),
    )
    .await;

    // 11.4 迁移其余租户的异步任务进度表（默认租户已在 init_tenant_tables 中完成）
    tracing::info!("正在迁移租户任务进度表...");
    run_init_step(
        &mut failures,
        "其余租户任务进度表迁移",
        migrate_all_tenant_task_queue_tables(&pool),
    )
    .await;

    // 11.5 迁移其余租户的 MCP 资产治理表（默认租户已在 init_tenant_tables 中完成）
    tracing::info!("正在迁移租户 MCP 治理表...");
    run_init_step(
        &mut failures,
        "其余租户 MCP 治理表迁移",
        migrate_all_tenant_mcp_tables(&pool),
    )
    .await;

    // 11.6 迁移其余租户的 SCADA 组态模块表（默认租户已在 init_tenant_tables 中完成）
    tracing::info!("正在迁移租户 SCADA 组态表...");
    run_init_step(
        &mut failures,
        "其余租户 SCADA 组态表迁移",
        migrate_all_tenant_scada_tables(&pool),
    )
    .await;

    // 12. 初始化知识库模块 public 表
    tracing::info!("正在初始化知识库模块 public 表...");
    run_init_step(
        &mut failures,
        "知识库模块 public 表",
        init_knowledge_module_public(&pool),
    )
    .await;

    // 12.5 网关多实例协调表（附录 D.2：租约 / 票据 / 事件 / 限流）
    tracing::info!("正在初始化网关协调表...");
    run_init_step(
        &mut failures,
        "网关协调表（sys_gateway_*）",
        migrate_gateway_tables(&pool),
    )
    .await;

    // 13. 预加载 schema 缓存（供 middleware/ service 层使用）
    run_init_step(
        &mut failures,
        "schema 缓存预加载",
        preload_schema_cache(&pool),
    )
    .await;

    // 14. 释放迁移互斥锁（后续实例可以开始幂等 DDL）
    release_migration_lock(&mut migration_lock).await;

    if failures.is_empty() {
        tracing::info!("数据库初始化完成！");
        Ok(())
    } else {
        Err(anyhow!(
            "数据库初始化部分步骤失败（其余步骤已继续执行，可查看上方的 warn 日志）: {}",
            failures.join("、")
        ))
    }
}

/// 从环境变量初始化 PostgreSQL 数据库
#[allow(dead_code)]
pub async fn init_postgres_database_from_env() -> Result<()> {
    let config = PostgresConfig::from_env()?;
    init_postgres_database(config).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_run_init_only_for_new_or_empty_database() {
        // 新建库 → 必须初始化
        assert!(should_run_init(true, false, false));
        // 已存在且核心表齐全 → 跳过（本次改造的核心行为）
        assert!(!should_run_init(false, true, false));
        // 已存在但缺核心表（手工建的裸库）→ 仍初始化
        assert!(should_run_init(false, false, false));
        // PG_INIT_ON_EXISTING=true → 任何情况都初始化
        assert!(should_run_init(false, true, true));
    }

    /// 护栏：嵌入式 SQL 脚本不得把 PostgreSQL 保留字当成未加引号的列名
    ///
    /// 2026-12-16 踩坑：`tenant_scada_migration.sql` 写过 `offset NUMERIC(18,6)` —— `OFFSET` 是
    /// PG 保留字（`pg_get_keywords().catcode = 'R'`），未加引号直接让 `CREATE TABLE scada_point`
    /// 语法错误；而每个 SQL 文件在单事务里执行 → 整份 SCADA 迁移回滚 → 启动时报
    /// 「数据库初始化部分步骤失败: 租户表结构」。这里按「行首未加引号的标识符 + 常见列类型」
    /// 的列定义形态扫描全部嵌入脚本，命中保留字即失败（保留字表与
    /// `crates/service/src/tenant_service.rs::RESERVED_SQL_KEYWORDS` 同源）。
    #[test]
    fn embedded_sql_column_names_avoid_pg_reserved_keywords() {
        const SCRIPTS: [(&str, &str); 13] = [
            ("gateway_migration.sql", include_str!("sql/gateway_migration.sql")),
            (
                "knowledge_module_migration.sql",
                include_str!("sql/knowledge_module_migration.sql"),
            ),
            (
                "mcp_module_migration.sql",
                include_str!("sql/mcp_module_migration.sql"),
            ),
            (
                "ops_module_migration.sql",
                include_str!("sql/ops_module_migration.sql"),
            ),
            (
                "public_initial_data.sql",
                include_str!("sql/public_initial_data.sql"),
            ),
            (
                "public_migration.sql",
                include_str!("sql/public_migration.sql"),
            ),
            ("public_tables.sql", include_str!("sql/public_tables.sql")),
            (
                "task_queue_migration.sql",
                include_str!("sql/task_queue_migration.sql"),
            ),
            (
                "tenant_initial_data.sql",
                include_str!("sql/tenant_initial_data.sql"),
            ),
            (
                "tenant_scada_migration.sql",
                include_str!("sql/tenant_scada_migration.sql"),
            ),
            ("tenant_tables.sql", include_str!("sql/tenant_tables.sql")),
            (
                "tenant_workflow_migration.sql",
                include_str!("sql/tenant_workflow_migration.sql"),
            ),
            (
                "terminal_module_migration.sql",
                include_str!("sql/terminal_module_migration.sql"),
            ),
        ];

        const RESERVED_SQL_KEYWORDS: &str =
            "all analyse analyze and any array as asc asymmetric both case cast \
             check collate collation column concurrently constraint create cross current_catalog \
             current_date current_role current_schema current_time current_timestamp current_user \
             default deferrable desc distinct do else end except false fetch for foreign freeze \
             from full grant group having ilike in initially inner intersect into is isnull join \
             lateral leading left like limit localtime localtimestamp natural not notnull null \
             offset on only or order outer overlaps placing primary references returning right \
             select session_user similar some symmetric table tablesample then to trailing true \
             union unique user using variadic verbose when where window with";

        // 只扫描列定义形态：行首未加引号的标识符 + 常见列类型
        const COLUMN_TYPES: [&str; 27] = [
            "bigint", "bigserial", "varchar", "text", "jsonb", "boolean", "smallint", "integer",
            "int", "numeric", "decimal", "timestamptz", "timestamp", "uuid", "real", "double",
            "bytea", "date", "time", "char", "serial", "bool", "int2", "int4", "int8", "float4",
            "float8",
        ];

        let mut offenders = Vec::new();
        for (file, sql) in SCRIPTS {
            for (idx, line) in sql.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.starts_with("--") {
                    continue;
                }
                let mut parts = trimmed.split_whitespace();
                let (Some(ident), Some(type_token)) = (parts.next(), parts.next()) else {
                    continue;
                };
                // 带引号的标识符（"offset"）已安全；只检查裸标识符（未加引号会被折叠成小写）
                if !ident
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                {
                    continue;
                }
                let type_name = type_token
                    .trim_end_matches(|c| c == ',' || c == '(')
                    .to_ascii_lowercase();
                if !COLUMN_TYPES.contains(&type_name.as_str()) {
                    continue;
                }
                if RESERVED_SQL_KEYWORDS.split_whitespace().any(|k| k == ident) {
                    offenders.push(format!("{file}:{}: {trimmed}", idx + 1));
                }
            }
        }

        assert!(
            offenders.is_empty(),
            "以下 SQL 列定义把 PostgreSQL 保留字用作未加引号的列名（会报 syntax error，必须加双引号）:\n{}",
            offenders.join("\n")
        );
    }

    #[test]
    fn test_postgres_config_default() {
        let config = PostgresConfig::default();
        assert_eq!(config.host, "localhost");
        assert_eq!(config.port, 5432);
        assert_eq!(config.database, "assets_platform");
        assert_eq!(config.username, "postgres");
        assert_eq!(config.password, "postgres");
        assert!(config.read_replicas.is_empty());
    }

    #[test]
    fn test_postgres_config_connection_string() {
        let config = PostgresConfig::default();
        let conn_str = config.connection_string();
        assert!(conn_str.contains("postgres://postgres:postgres@localhost:5432/assets_platform"));
    }

    #[test]
    fn test_parse_read_replicas_multi_host() {
        // 用纯查询闭包而不是 std::env::set_var：测试并发执行时不互相踩环境变量
        let replicas = PostgresConfig::parse_read_replicas(&|key: &str| {
            (key == "PG_READ_HOSTS")
                .then(|| "192.168.1.101:5432:3,192.168.1.102:5432:1".to_string())
        });
        assert_eq!(replicas.len(), 2);
        assert_eq!(replicas[0].host, "192.168.1.101");
        assert_eq!(replicas[0].port, 5432);
        assert_eq!(replicas[0].weight, 3);
        assert_eq!(replicas[1].host, "192.168.1.102");
        assert_eq!(replicas[1].weight, 1);
    }

    #[test]
    fn test_parse_read_replicas_empty() {
        let replicas = PostgresConfig::parse_read_replicas(&|_: &str| None);
        assert!(replicas.is_empty());
    }

    // ── 2026-11-30：`pool timed out while waiting for an open connection` 回归 ──────

    /// `.env.toml` 里的连接池参数必须真正生效（此前 `from_env` 未读取，全部走默认值）
    #[test]
    fn pool_options_are_read_from_lookup() {
        let values = std::collections::HashMap::from([
            ("PG_HOST", "127.0.0.1"),
            ("PG_PORT", "6543"),
            ("PG_DATABASE", "demo"),
            ("PG_USERNAME", "app"),
            ("PG_PASSWORD", "secret"),
            ("PG_MAX_CONNECTIONS", "42"),
            ("PG_MIN_CONNECTIONS", "3"),
            ("PG_CONNECT_TIMEOUT", "7"),
            ("PG_IDLE_TIMEOUT", "60"),
        ]);

        let config = PostgresConfig::from_lookup(|key| values.get(key).map(ToString::to_string))
            .expect("配置应解析成功");

        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 6543);
        assert_eq!(config.database, "demo");
        assert_eq!(config.username, "app");
        assert_eq!(config.password, "secret");
        assert_eq!(config.max_connections, 42);
        assert_eq!(config.min_connections, 3);
        assert_eq!(config.connect_timeout, 7);
        assert_eq!(config.idle_timeout, 60);
    }

    /// `bootstrap::config` 会同时写 `PG_*` 与 `POSTGRES_*`，缺前者时后者必须兜住
    #[test]
    fn postgres_prefix_is_accepted_as_fallback() {
        let config = PostgresConfig::from_lookup(|key| match key {
            "POSTGRES_DATABASE" => Some("legacy".to_string()),
            "POSTGRES_CONNECT_TIMEOUT" => Some("45".to_string()),
            _ => None,
        })
        .expect("POSTGRES_* 回退应生效");

        assert_eq!(config.database, "legacy");
        assert_eq!(config.connect_timeout, 45);
        assert_eq!(config.max_connections, 10, "未配置时沿用默认值");
    }

    /// 配错的值必须报错，而不是静默回落（否则又变成「改了不生效」）
    #[test]
    fn invalid_pool_option_fails_loudly() {
        let err = PostgresConfig::from_lookup(|key| {
            (key == "PG_CONNECT_TIMEOUT").then(|| "abc".to_string())
        })
        .expect_err("非法 PG_CONNECT_TIMEOUT 应报错");

        assert!(err.to_string().contains("PG_CONNECT_TIMEOUT"), "{err}");
    }

    #[test]
    fn resolve_ipv4_skips_ip_literals_and_socket_paths() {
        assert_eq!(resolve_ipv4("127.0.0.1", 5432), None);
        assert_eq!(resolve_ipv4("::1", 5432), None);
        assert_eq!(resolve_ipv4("/var/run/postgresql", 5432), None);
        assert_eq!(resolve_ipv4("", 5432), None);
    }

    /// Windows 的 `localhost` 会先解析出 `::1`；能解析出 IPv4 时必须优先固定 IPv4
    #[test]
    fn resolve_ipv4_prefers_ipv4_for_localhost() {
        if let Some(ip) = resolve_ipv4("localhost", 5432) {
            assert!(ip.is_ipv4(), "应优先返回 IPv4: {ip}");
        }
    }

    /// 连接选项要真正把 IPv4 固定进 `hostaddr`（修复建池超时的关键）
    #[test]
    fn connect_options_pin_ipv4_hostaddr() {
        let config = PostgresConfig {
            host: "localhost".to_string(),
            ..Default::default()
        };
        // 环境里 localhost 没有 IPv4 记录（如纯 IPv6 容器）时跳过
        let Some(expected) = resolve_ipv4("localhost", config.port) else {
            return;
        };

        let options = config.connect_options().expect("连接串应可解析");
        let debug = format!("{options:?}");
        assert!(
            debug.contains(&format!("hostaddr: Some({expected})")),
            "hostaddr 未固定为 IPv4: {debug}"
        );
    }

    /// 真实建池冒烟（默认忽略，需要本机 PostgreSQL）
    ///
    /// 刻意用 `host = "localhost"` 走一遍 `resolve_ipv4` + `create_pool`
    /// （`min_connections = 2` 会串行建两条连接）：若 `::1` 黑洞未被规避，
    /// Windows 上耗时会超过 `acquire_timeout` 并以 `PoolTimedOut` 失败。
    ///
    /// 运行：`$env:PG_PASSWORD='123456'; cargo test -p database pool_creation -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "需要本机 PostgreSQL（默认 127.0.0.1:5432，账号 postgres）"]
    async fn pool_creation_with_localhost_succeeds() {
        let mut config = PostgresConfig::from_env().expect("PG 环境变量应可解析");
        config.host = "localhost".to_string(); // 刻意用 localhost 验证 IPv4 优选
        config.database = DEFAULT_POSTGRES_DB.to_string(); // 一定存在的管理库
        config.min_connections = 2;
        config.connect_timeout = 30;

        let started = std::time::Instant::now();
        let options = config.connect_options().expect("连接串应可解析");
        let pool = create_pool(
            &config,
            &config.host,
            config.port,
            "冒烟",
            options,
            config.max_connections,
            config.min_connections,
        )
        .await
        .expect("建池应成功（localhost 的 ::1 黑洞应已被规避）");
        drop(pool);

        assert!(
            started.elapsed() < Duration::from_secs(10),
            "localhost 建池耗时 {:?}，IPv4 优选可能没生效",
            started.elapsed()
        );
    }
}
