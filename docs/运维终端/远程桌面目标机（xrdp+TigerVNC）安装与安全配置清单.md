# 远程桌面目标机（xrdp + TigerVNC）安装与安全配置清单

> **关联文档**：[`远程桌面（RDP+VNC）实施方案.md`](./远程桌面（RDP+VNC）实施方案.md)（下称“实施方案”，本清单是其 §0.2「目标机侧安装与加固」的落地稿，口径与 §10.2 / §10.4 严格一致）
> **适用系统**：Ubuntu 22.04 / 24.04、Debian 12、Rocky Linux 9 / AlmaLinux 9（openEuler 22.03 见 §3 备注）
> **前提**：平台侧只做「WebSocket 与 TCP 字节中继」，协议服务端由目标机自带 —— 所以本清单里的端口必须**只对平台后端可达**
> **实施状态**：目标机侧**尚未执行**；平台侧遗留项（单测未跑通 / S0 浏览器段未跑 / RDP 渲染器留白）见实施方案 §11.2 与 §11.4 的上线判定
> **状态**：待实施（与实施方案 §9.3 的 P0 spike 同步执行） · **更新日期**：2026-12-08

---

## 0. 三条铁律（先看这个，再看命令）

1. **3389 / 590x 绝不对公网开放**：唯一入口是平台后端（出网固定 IP 或固定网段）。云安全组 + 主机防火墙**双层收口**，缺一不可。
2. **密码与证书不落明文**：VNC 密码文件权限 `600`；xrdp 私钥 `600` 且属主 `xrdp`；平台侧 VNC 密码以 AES-256-GCM 密文入库（实施方案 §2 D5）。
3. **不用管理员账号开图形会话**：专门建一个只用于桌面的账号（推荐统一进 `tsusers` 组），禁 root 直连。

---

## 1. 选型矩阵（先决定装哪个）

| 场景 | 装什么 | 默认端口 | 说明 |
|---|---|---|---|
| 单人独占 Linux 桌面（**推荐**） | TigerVNC `vncserver@.service` 多实例 | 5901 / 5902 … | 每用户独立 X 会话，互不干扰；平台里「一个目标 = 一个端口」 |
| 多人看同一块屏（投屏 / 演示） | TigerVNC 单实例 + `-alwaysshared` | 5901 | 天然适合「一个操作 + 多人旁观」；只读仍是客户端侧选项（实施方案 §10.3） |
| 还要兼容 `mstsc` / Windows 客户端 | xrdp（后端挂 Xorg 或 Xvnc） | 3389 | 平台用 WASM 客户端连同一个端口，Windows 侧**也**能直接连 |
| 两者都要 | xrdp + TigerVNC 并存 | 3389 + 590x | 端口分离，权限点与审计分开（`desktop:target:*` 按协议区分） |

> **不要装的东西**：`vnc4server`（早已废弃）、`gnome-remote-desktop` 的 RDP（绑在登录会话上，与 xrdp 抢 3389）、完整 GNOME 全家桶（只为了远程桌面装 2 GB 依赖不值得，`xfce4` 足够）。

---

## 2. Ubuntu / Debian 安装

```bash
sudo apt update
# 桌面环境按需二选一：xfce4（轻，推荐）或 mate-desktop-environment
sudo apt install -y xrdp tigervnc-standalone-server dbus-x11 x11-xserver-utils xfce4

# xrdp 需要能读 TLS 私钥
sudo adduser xrdp ssl-cert
sudo systemctl enable --now xrdp

# 验收：应看到 3389 在听
sudo ss -ltnp | grep 3389
```

要点：

- `dbus-x11` 必装，否则 xfce 会话起来就黑屏 / 立刻退出。
- Debian 12 的 `tigervnc-standalone-server` 自带 `vncserver`，**不要**再装 `tigervncserver`（同名冲突）。
- 若机器原本跑 GDM 且是 Wayland 会话，xrdp 的 `[Xorg]` 后端会失败 —— 见 §9 排障表「Wayland」。

---

## 3. RHEL / Rocky / AlmaLinux 9

```bash
sudo dnf install -y epel-release
sudo dnf install -y xrdp tigervnc-server dbus-x11 xorg-x11-xinit

sudo systemctl enable --now xrdp
sudo firewall-cmd --permanent --add-rich-rule='rule family=ipv4 source address=10.20.0.0/24 port port=3389 protocol=tcp accept'
sudo firewall-cmd --reload
```

SELinux 注意（RHEL 系默认 enforcing）：

```bash
# 查看是否拦了 xrdp
sudo ausearch -m avc -ts recent | grep -i xrdp
# 改端口时必须登记端口类型（默认 3389 已登记）
sudo semanage port -a -t xrdp_port_t -p tcp 3390 || sudo semanage port -m -t xrdp_port_t -p tcp 3390
sudo setsebool -P xrdp_execmem 1   # 仅在 AVC 明确要求时开
```

> openEuler 22.03：`dnf install xrdp` 在 EPEL 里，源可能不含 `tigervnc-server` 的 systemd unit，此时按 §5 的 unit 手写一份即可。
---

## 4. xrdp 配置（关键项，逐条照改）

### 4.1 `/etc/xrdp/xrdp.ini`

```ini
[Globals]
; tls 是保守默认：2026-12-25 C0 spike 已实测 negotiate 下 IronRDP WASM 经 Devolutions Gateway 可登录到桌面
; （实施方案 §9.3.3 G6），但 NLA 未单独验证 ⇒ 拿不准就保持 tls
security_layer=tls
crypt_level=high
bitmap_cache=true
bitmap_compression=true
max_bpp=24
; 监听所有地址，由防火墙收口（不要绑 127.0.0.1，平台要跨机连）
address=0.0.0.0
port=3389
```

**必须删掉的段**（它们会额外监听 5910 / 5911 等端口，把安全面放大）：

```ini
; [vnc-any]    ; 直连任意 VNC
; [rdp-any]    ; 直连任意 RDP
; [sesman-any] ; 任意后端
; [neutrinordp-any]
```

只保留真正的登录入口（`[Xorg]` 与 `[Xvnc]`，视后端而定）。改完 `sudo systemctl restart xrdp`。

### 4.2 `/etc/xrdp/sesman.ini`

```ini
[Globals]
MaxSessions=10
KillDisconnected=false
DisconnectedTimeLimit=0
IdleTimeLimit=0            ; 空闲/最长口径统一交给平台（DESKTOP_IDLE_TIMEOUT_SECS），避免两处打架

[Security]
AllowRootLogin=false
MaxLoginRetry=3
TerminalServerUsers=tsusers
TerminalServerAdmins=tsadmins
```

配套建组并把授权用户加进去（**只加桌面专用账号**）：

```bash
sudo groupadd -f tsusers
sudo groupadd -f tsadmins
sudo usermod -aG tsusers tsuser
# 注意：配置了 TerminalServerUsers 之后，未入组的账号即使密码正确也登不上
```

### 4.3 会话启动脚本 `/etc/xrdp/startwm.sh`（黑屏的头号原因）

```bash
#!/bin/sh
if test -r /etc/profile; then . /etc/profile; fi
# 老 xrdp 的经典做法：清掉从服务继承来的 dbus / runtime 变量，否则 xfce 起不来
unset DBUS_SESSION_BUS_ADDRESS
unset SESSION_MANAGER
if [ -z "$XDG_RUNTIME_DIR" ]; then export XDG_RUNTIME_DIR=/run/user/$(id -u); fi
exec startxfce4
```

```bash
sudo chmod +x /etc/xrdp/startwm.sh
```

### 4.4 TLS 证书

xrdp 默认用 `/etc/xrdp/cert.pem` + `/etc/xrdp/key.pem`。自签足够跑通，但**WASM 客户端对目标证书的校验策略需在实施方案 §9.3 S1 中确认**：若它强制校验链，则要么用内网 CA 签发并让平台侧信任，要么改为在 Gateway 侧终结 TLS。生成自签证书：

```bash
sudo openssl req -x509 -newkey rsa:2048 -nodes \
  -keyout /etc/xrdp/key.pem -out /etc/xrdp/cert.pem -days 825 \
  -subj "/CN=$(hostname -f)"
sudo chown xrdp:xrdp /etc/xrdp/key.pem /etc/xrdp/cert.pem
sudo chmod 600 /etc/xrdp/key.pem
sudo chmod 644 /etc/xrdp/cert.pem
sudo systemctl restart xrdp
```

---

## 5. TigerVNC 配置（多用户多实例）

### 5.1 每个用户设一次 VNC 密码

```bash
sudo -u tsuser vncpasswd          # 交互输入，写入 ~/.vnc/passwd
sudo chmod 600 /home/tsuser/.vnc/passwd
```

> VNC 密码只有 8 位有效字符（RFB 协议限制），**不要**把它当成强口令用；真正的边界是「网络不可达 + 平台票据 + 只读/账号隔离」。若需要更强认证，改用 `-SecurityTypes TLSNone,X509None` 或直接走 xrdp。

### 5.2 systemd 模板单元 `/etc/systemd/system/vncserver@.service`

```ini
[Unit]
Description=TigerVNC server for %i on display :%i
After=network.target

[Service]
Type=simple
User=%i
PAMName=login
Environment="HOME=/home/%i"
ExecStartPre=-/usr/bin/vncserver -kill :%i
ExecStart=/usr/bin/vncserver :%i -fg -geometry 1920x1080 -depth 24 -localhost no -SecurityTypes VncAuth -xstartup /home/%i/.vnc/xstartup
ExecStop=/usr/bin/vncserver -kill :%i
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

启用（`:1` 对应 5901，`:2` 对应 5902，**display 号 + 5900 = 端口**）：

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now vncserver@tsuser
echo 'tsuser 需要 :1，第二个账号用 vncserver@tsuser2 并改 :2（见 unit 的 %i 用法说明）'
```

> 注意：`vncserver@.service` 的 `%i` 同时当「用户名」和「display 号」用时，一个账号只能占一个固定 display。多实例正确做法是**每账号一个专用 unit**（复制成 `vncserver-tsuser.service`，在 `ExecStart` 里写死 `:1`），或在 unit 里改用 `%i` 只作账号、display 由 `Environment=VNC_DISPLAY=:1` 提供。落地时按「一账号一 unit」最省事，也最不容易踩端口冲突。

### 5.3 `~/.vnc/xstartup`

```sh
#!/bin/sh
unset SESSION_MANAGER
unset DBUS_SESSION_BUS_ADDRESS
[ -x /etc/X11/xinit/xinitrc ] && exec /etc/X11/xinit/xinitrc
exec startxfce4
```

```bash
chmod +x ~/.vnc/xstartup
```

### 5.4 共享 / 演示形态

```bash
vncserver :1 -fg -geometry 1920x1080 -depth 24 -localhost no -alwaysshared -SecurityTypes VncAuth
```

> `-alwaysshared` 允许多人同时连同一块屏；「只读旁观」是客户端能力（noVNC 的 `viewOnly`），服务端不强制 —— 与实施方案 §10.3 的口径一致。
---

## 6. 网络与防火墙（**唯一入口收口**，本清单最重要的一节）

### 6.1 原则

- 只放行**平台后端的出网地址**（示例用 `10.20.0.10`，多实例就写整个后端网段 `10.20.0.0/24`）。
- 双层：**云安全组 / 上游 ACL** + **主机防火墙**。只做一层等于没做。
- 禁止任何 `0.0.0.0/0` 规则；公网 IP 直连一律视为事故。

### 6.2 ufw（Ubuntu / Debian）

```bash
sudo ufw default deny incoming
sudo ufw default allow outgoing
sudo ufw allow from 10.20.0.10 to any port 3389 proto tcp comment 'rdp from platform backend'
sudo ufw allow from 10.20.0.10 to any port 5901 proto tcp comment 'vnc from platform backend'
sudo ufw --force enable
sudo ufw status verbose
```

### 6.3 firewalld（RHEL / Rocky / Alma）

```bash
sudo firewall-cmd --permanent --add-rich-rule='rule family=ipv4 source address=10.20.0.10/32 port port=3389 protocol=tcp accept'
sudo firewall-cmd --permanent --add-rich-rule='rule family=ipv4 source address=10.20.0.10/32 port port=5901 protocol=tcp accept'
sudo firewall-cmd --reload
sudo firewall-cmd --list-rich-rules
```

### 6.4 nftables（已有统一 nft 规则集的机器）

```nft
table inet filter {
  chain input {
    type filter hook input priority 0; policy drop;
    iif lo accept
    ct state established,related accept
    tcp dport 22 accept
    ip saddr 10.20.0.10 tcp dport { 3389, 5901 } accept
  }
}
```

### 6.5 收口复核（**必须全部通过**）

```bash
# 本机在听什么
sudo ss -ltnp | grep -E '3389|590[0-9]'
# 从「平台后端」机器看：可达
nc -vz 10.20.1.31 3389
nc -vz 10.20.1.31 5901
# 从「任意其他机器」看：必须超时（不是 refused 也不该是 open）
nc -vz -w 3 10.20.1.31 3389
```

---

## 7. 加固清单（逐项打勾）

| 项 | 做法 | 验收 |
|---|---|---|
| 禁 root 直连 | `sesman.ini` 的 `AllowRootLogin=false`；sshd 侧 `PermitRootLogin no` | 用 root 连 RDP 失败、日志有拒绝记录 |
| 登录重试限制 | `MaxLoginRetry=3` | 连续错 3 次即断，无暴力枚举空间 |
| 账号隔离 | 桌面专用账号 + `tsusers` 组；与运维/管理员账号分离 | `id tsuser` 只在该组 |
| 多余入口清理 | 删 `xrdp.ini` 的 `[vnc-any]` / `[rdp-any]` / `[sesman-any]` / `[neutrinordp-any]` | `ss -ltnp` 只剩 3389（和 590x） |
| 私钥权限 | `chmod 600 /etc/xrdp/key.pem`、`chown xrdp:xrdp` | `ls -l` 复核 |
| VNC 密码文件 | `chmod 600 ~/.vnc/passwd` | `ls -l ~/.vnc/passwd` |
| 暴力破解封禁 | `fail2ban` 见下 | 故意错 3 次后 `fail2ban-client status xrdp` 有封禁 |
| 会话口径统一 | 目标机 `IdleTimeLimit=0`，空闲/最长由平台 `DESKTOP_IDLE_TIMEOUT_SECS` 统一收口 | 平台侧断开会话，目标机会话随之退出或被回收 |
| 最小桌面 | 只装 `xfce4`，不装完整 GNOME/KDE | `dpkg -l | grep -c gnome-shell` 为 0 |
| 补丁 | 定期 `apt upgrade xrdp tigervnc` / `dnf update xrdp tigervnc-server` | 版本不低于发行版最新 |
| SELinux（RHEL） | 不整机 `setenforce 0`；按 AVC 精确放行 | `getenforce` 仍为 `Enforcing` |

### 7.1 fail2ban（xrdp）

```ini
# /etc/fail2ban/jail.d/xrdp.conf
[xrdp-sesman]
enabled  = true
port     = 3389
filter   = xrdp-sesman
logpath  = /var/log/xrdp-sesman.log
maxretry = 3
findtime = 10m
bantime  = 1h
```

```bash
sudo systemctl restart fail2ban
sudo fail2ban-client status xrdp-sesman
```

> TigerVNC 的 `VncAuth` 失败日志在 journal 里，没有现成 filter；若需要，写一条 `journalmatch` 自定义 filter，或直接把「网络不可达」当主防线（推荐，成本最低）。
---

## 8. 平台侧对接清单（目标机就绪后，在 `/ops/desktop` 里填）

| 项 | 填什么 / 校验什么 |
|---|---|
| 目标名称 | 唯一（`uk_ops_desktop_target_name`）；建议 `资产编号-协议`，如 `SRV-0123-rdp` |
| 协议 | `rdp`（xrdp / Windows）或 `vnc`（TigerVNC） |
| host / port | 内网 IP + 上表端口（3389 / 5901…）；**不要填域名**（白名单按解析后的 IP 校验，域名反而多一层不确定） |
| 只读 | 演示 / 旁观场景勾选（前端强制，非服务端强制，见实施方案 §10.3） |
| 并发上限 | 默认 3；单人桌面建议 1，共享屏按需 |
| VNC 密码 | 若由平台代管：填在表单（AES-256-GCM 密文落库）；否则前端每次手输 |
| 连通性 | 点「测试连通性」：RDP 应返回 TPKT 响应、VNC 应返回 `RFB 003.008` |
| 平台白名单 | 目标 IP 必须落在后端环境变量 `DESKTOP_ALLOWED_CIDRS`，端口在 `DESKTOP_ALLOWED_PORTS` |
| 出口放行 | 平台后端出网 IP 已加入目标机防火墙（§6） |
| 审计 | `ops_desktop_session` 能看到本次会话行，`bytes_in/out` 非 0 |

---

## 9. 验证与排障

### 9.1 目标机侧验证（5 步，全绿才算装好）

```bash
sudo systemctl status xrdp --no-pager
sudo ss -ltnp | grep -E '3389|590[0-9]'
sudo ss -ltnp | grep -E '5910|5911' && echo '有额外端口，回 §4.1 删多余段' || echo 'OK 无额外端口'
ls -l /etc/xrdp/key.pem ~/.vnc/passwd 2>/dev/null   # 权限必须是 600
sudo tail -n 50 /var/log/xrdp-sesman.log
```

### 9.2 从平台后端机器验证

```bash
nc -vz 10.20.1.31 3389
nc -vz 10.20.1.31 5901
# 有桌面的机器上做端到端验证（可选）
xfreerdp /v:10.20.1.31 /u:tsuser /cert:ignore
vncviewer 10.20.1.31:5901
```

### 9.3 排障对照表

| 症状 | 常见原因 | 处理 |
|---|---|---|
| 连上后黑屏 / 一闪就退 | `startwm.sh` 没执行或 dbus 冲突 | 按 §4.3 改脚本；看 `~/.xsession-errors`、`journalctl -u xrdp -n 100` |
| 密码正确但认证失败 | xrdp 读不了私钥 / 账号不在 `tsusers` | `adduser xrdp ssl-cert`、`chmod 600 key.pem`、`usermod -aG tsusers <user>` |
| 报 NLA / SASL / CredSSP 错误 | `security_layer=negotiate` 但缺 Kerberos | 先改 `security_layer=tls`（实施方案 §9.3 S3） |
| 会话被莫名踢掉 | `MaxSessions` 满 / `IdleTimeLimit` | 调 `sesman.ini`，或统一交给平台侧超时 |
| 端口通但画面不动 | 主机是 Wayland 会话，`[Xorg]` 后端失败 | 关 Wayland（`/etc/gdm3/custom.conf` 的 `WaylandEnable=false`）或改 `[Xvnc]` 后端 |
| 只有本机能连 | 防火墙只放行了 `127.0.0.1` / `localhost` | `vncserver` 的 `-localhost no`（§5.2 已含）、`xrdp.ini` 的 `address=0.0.0.0` |
| 平台报 502 目标不可达 | 安全组 / 防火墙 / 端口不符 | 回到 §6.5 三条复核命令逐条跑 |
| 平台报 403 无权访问 | 目标 IP 不在 `DESKTOP_ALLOWED_CIDRS` | 改后端环境变量并重启，或把目标换到内网段 |

---

## 10. 一键脚本（Ubuntu 22.04 / 24.04：xrdp + TigerVNC 双装）

```bash
#!/usr/bin/env bash
# 用法：sudo bash install-remote-desktop.sh 10.20.0.0/24
# 只装软件 + 收口防火墙；不建用户、不设 VNC 密码（敏感动作留给人工）
set -euo pipefail
ALLOW_CIDR="${1:-10.20.0.0/24}"

apt update
DEBIAN_FRONTEND=noninteractive apt install -y \
  xrdp tigervnc-standalone-server dbus-x11 x11-xserver-utils xfce4 fail2ban

adduser xrdp ssl-cert || true

openssl req -x509 -newkey rsa:2048 -nodes \
  -keyout /etc/xrdp/key.pem -out /etc/xrdp/cert.pem -days 825 \
  -subj "/CN=$(hostname -f)"
chown xrdp:xrdp /etc/xrdp/key.pem /etc/xrdp/cert.pem
chmod 600 /etc/xrdp/key.pem

sed -i 's/^security_layer=.*/security_layer=tls/' /etc/xrdp/xrdp.ini
sed -i 's/^AllowRootLogin=.*/AllowRootLogin=false/' /etc/xrdp/sesman.ini || true
grep -q '^MaxLoginRetry=' /etc/xrdp/sesman.ini || sed -i '/^\[Security\]/a MaxLoginRetry=3' /etc/xrdp/sesman.ini

printf '%s\n' '#!/bin/sh' 'unset DBUS_SESSION_BUS_ADDRESS' 'unset SESSION_MANAGER' \
  'if [ -z "$XDG_RUNTIME_DIR" ]; then export XDG_RUNTIME_DIR=/run/user/$(id -u); fi' \
  'exec startxfce4' > /etc/xrdp/startwm.sh
chmod +x /etc/xrdp/startwm.sh

systemctl enable --now xrdp

ufw --force reset >/dev/null
ufw default deny incoming
ufw default allow outgoing
ufw allow from "$ALLOW_CIDR" to any port 3389 proto tcp comment 'rdp from platform backend'
ufw allow from "$ALLOW_CIDR" to any port 5901 proto tcp comment 'vnc from platform backend'
ufw --force enable

systemctl enable --now fail2ban || true

echo "完成：xrdp=3389；TigerVNC 需手动 vncpasswd + 起 :1；仅放行 $ALLOW_CIDR"
ss -ltnp | grep -E '3389|590[0-9]' || true
```

> 脚本刻意**不做**的四件事：建用户、设 VNC 密码、改云安全组、删 `xrdp.ini` 多余段（后者涉及人工判断后端）。这四件按 §4 / §5 / §6 手工执行。

---

## 11. 回滚

```bash
sudo systemctl disable --now xrdp
sudo systemctl disable --now vncserver@tsuser 2>/dev/null || true
sudo apt purge -y xrdp tigervnc-standalone-server
sudo ufw delete allow from 10.20.0.10 to any port 3389 proto tcp
sudo ufw delete allow from 10.20.0.10 to any port 5901 proto tcp
# RHEL
sudo dnf remove -y xrdp tigervnc-server
sudo firewall-cmd --permanent --remove-rich-rule='rule family=ipv4 source address=10.20.0.10/32 port port=3389 protocol=tcp accept'
sudo firewall-cmd --reload
```

平台侧同步：把对应 `ops_desktop_target` 置 `enabled=0` 或软删，避免用户点到「目标不可达」。

---

## 12. 变更记录

| 日期 | 变更 | 说明 |
|---|---|---|
| 2026-12-08 | 初稿 | 覆盖 Ubuntu / Debian / RHEL 系安装、xrdp 与 TigerVNC 关键配置、防火墙双层收口、11 项加固、排障对照表、一键脚本与回滚；与实施方案 §0.2 / §9.3 / §10 口径一致 |
| 2026-12-25 | §4.1 `security_layer` 注释补实测口径 | 依据实施方案 §9.3.3 G6（C0 spike：浏览器 → Devolutions Gateway → xrdp 3389 出图），`security_layer=negotiate` 下 IronRDP WASM 能正常拉起 xrdp 登录框（`withUsername` 预填用户名、密码在 xrdp 会话选择框里填）；**默认仍写 `tls`**，NLA 未单独验证；§7 排障表「报 NLA / SASL / CredSSP 错误 → 先改 `tls`」不变 |
