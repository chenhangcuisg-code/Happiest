import { isTauri } from "@tauri-apps/api/core";
import { Eye, Monitor, MousePointer2, RefreshCw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Dialog } from "./dialog";
import { invoke, mobileClient } from "./native";
import { uiText as t } from "./ui-language";
import "./open-remote.css";

type Device = {
  id: string; name: string; platform: string; controlPresence: string; accepts: boolean; inSession: boolean;
};

const release = "https://github.com/pepedd864/open-remote-releases/releases/tag/v0.5.0";

function errorMessage(reason: string) {
  switch (reason) {
    case "missing": return t("请将 OpenRemote 安装到「应用程序」并启动。", "Install OpenRemote in Applications and start it.");
    case "unavailable": return t("请先启动 OpenRemote，确认已登录或已完成局域网配对，然后刷新。", "Start OpenRemote, sign in or pair over LAN, then refresh.");
    case "incompatible": return t("无法识别设备列表，请检查 OpenRemote 版本。", "Unexpected device list. Check your OpenRemote version.");
    case "stale": return t("设备状态已变，请刷新并重新选择。", "Device status changed. Refresh and select again.");
    case "rejected": return t("请求被拒绝，请在 OpenRemote 查看设备状态和权限。", "Request rejected. Check device status and permissions in OpenRemote.");
    case "browser": return t("无法打开下载页。", "Could not open the download page.");
    default: return t("未能确认结果，请先在 OpenRemote 检查后再重试。", "No confirmation. Check OpenRemote before retrying.");
  }
}

function status(device: Device) {
  if (device.inSession || device.controlPresence === "busy") return t("使用中", "Busy");
  if (!device.accepts || device.controlPresence !== "online") return t("不可用", "Unavailable");
  return "";
}

function DesktopPicker({ close }: { close: () => void }) {
  const [devices, setDevices] = useState<Device[]>([]);
  const [selected, select] = useState("");
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [sent, setSent] = useState("");
  const pending = useRef(false);
  const target = devices.find(device => device.id === selected);

  async function run(action: () => Promise<void>) {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError("");
    setSent("");
    try {
      await action();
    } catch (reason) {
      setError(String(reason));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  function refresh() {
    void run(async () => {
      select("");
      setDevices([]);
      setDevices(await invoke<Device[]>("open_remote_devices"));
    });
  }
  useEffect(refresh, []);

  function connect(device: Device, viewOnly: boolean) {
    void run(async () => {
      await invoke("open_remote_connect", { deviceId: device.id, viewOnly });
      setSent(device.name);
      select("");
    });
  }

  return <Dialog title={t("OpenRemote 远程桌面", "OpenRemote desktop")} busy={busy} close={close}
    headerAction={<button type="button" className="icon-button" disabled={busy} onClick={refresh}
      aria-label={t("刷新设备", "Refresh devices")}><RefreshCw /></button>}>
    <div className="open-remote">
      {error && <div className="form-error" role="alert">{errorMessage(error)}</div>}
      {["missing", "incompatible"].includes(error) &&
        <button type="button" onClick={() => void invoke("open_web_link", { url: release }).catch(() => setError("browser"))}>
          {t("下载 OpenRemote v0.5.0", "Download OpenRemote v0.5.0")}
        </button>}
      {busy && <p role="status">{target ? t("正在发送请求…", "Sending request…") : t("正在读取设备…", "Loading devices…")}</p>}
      {sent && <p role="status">{t("已发送请求，请在 OpenRemote 查看连接进度。", "Check OpenRemote for connection progress.")} · {sent}</p>}
      {!busy && !error && !devices.length && <p>{t("在 OpenRemote 登录或配对远端电脑后，点击刷新。", "Sign in or pair a computer in OpenRemote, then refresh.")}</p>}
      {!!devices.length && <>
        <div className="open-remote-list" role="group" aria-label={t("远程电脑", "Remote computers")}>
          {devices.map(device => <button type="button" key={device.id} disabled={busy || !!status(device)}
            aria-pressed={device.id === selected} onClick={() => { select(device.id); setError(""); setSent(""); }}>
            <Monitor aria-hidden="true" />
            <span><strong>{device.name}</strong><small>{device.platform} · {device.id}</small></span>
            <small>{status(device) || t("在线", "Online")}</small>
          </button>)}
        </div>
        {target && <>
          <p>{t("仅查看会打开画面。远程控制还会允许键盘和鼠标操作。", "View only shows the screen. Control also enables keyboard and mouse input.")}</p>
          <div className="open-remote-actions">
            <button type="button" className="primary" disabled={busy} onClick={() => connect(target, true)}>
              <Eye />{t("仅查看", "View only")}
            </button>
            <button type="button" disabled={busy} onClick={() => connect(target, false)}>
              <MousePointer2 />{t("远程控制", "Control")}
            </button>
          </div>
        </>}
      </>}
    </div>
  </Dialog>;
}

export function OpenRemote() {
  const [open, setOpen] = useState(false);
  if (mobileClient || !isTauri() || !navigator.platform.startsWith("Mac")) return null;
  return <>
    <button type="button" className="compact" onClick={() => setOpen(true)} aria-haspopup="dialog">
      <Monitor aria-hidden="true" />OpenRemote
    </button>
    {open && <DesktopPicker close={() => setOpen(false)} />}
  </>;
}
