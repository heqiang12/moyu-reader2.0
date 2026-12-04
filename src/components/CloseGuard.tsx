import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { resolveMainClose } from "../api/client";
import { loadCloseAction, saveCloseAction } from "../lib/storage";

// 主窗口点 X 时由 Rust 拦截并发 main:close-requested，这里决定退出还是留在托盘。
export default function CloseGuard() {
  const [asking, setAsking] = useState(false);
  const [remember, setRemember] = useState(false);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    listen("main:close-requested", () => {
      const saved = loadCloseAction();
      if (saved === "ask") {
        setRemember(false);
        setAsking(true);
      } else {
        void resolveMainClose(saved);
      }
    })
      .then((stop) => {
        if (disposed) void stop();
        else unlisten = stop;
      })
      .catch((error) => console.error("监听关闭事件失败:", error));
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  if (!asking) return null;

  const choose = (action: "tray" | "quit") => {
    if (remember) saveCloseAction(action);
    setAsking(false);
    void resolveMainClose(action);
  };

  return (
    <div className="modal-overlay">
      <div className="modal-content" role="dialog" aria-modal="true" aria-labelledby="close-confirm-title">
        <div className="modal-header" id="close-confirm-title">
          关闭主窗口
        </div>
        <div className="modal-body">直接退出程序，还是最小化到系统托盘继续在后台运行？</div>
        <label className="close-remember">
          <input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
          记住我的选择（可在设置中修改）
        </label>
        <div className="modal-actions">
          <button className="btn secondary small" onClick={() => choose("quit")}>
            直接退出
          </button>
          <button className="btn primary small" onClick={() => choose("tray")}>
            最小化到托盘
          </button>
        </div>
      </div>
    </div>
  );
}
