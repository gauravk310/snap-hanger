import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Keyboard, Power, RotateCcw, X } from "lucide-react";
import { AppSettings } from "../types";
import appLogo from "../assets/logo.png";

type ShortcutField = "toggleShortcut" | "searchShortcut";

const DEFAULT_TOGGLE = "Ctrl+Shift+H";
const DEFAULT_SEARCH = "Ctrl+Alt+F";

function formatKeyEvent(e: KeyboardEvent): string | null {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.shiftKey) mods.push("Shift");
  if (e.altKey) mods.push("Alt");
  if (e.metaKey) mods.push("Win");

  const code = e.code;
  if (
    code === "ControlLeft" ||
    code === "ControlRight" ||
    code === "ShiftLeft" ||
    code === "ShiftRight" ||
    code === "AltLeft" ||
    code === "AltRight" ||
    code === "MetaLeft" ||
    code === "MetaRight"
  ) {
    return null;
  }

  let keyName: string | null = null;
  if (code.startsWith("Key") && code.length === 4) {
    keyName = code.slice(3);
  } else if (code.startsWith("Digit") && code.length === 6) {
    keyName = code.slice(5);
  } else if (/^F([1-9]|1[0-2])$/.test(code)) {
    keyName = code;
  } else if (code === "Space") {
    keyName = "Space";
  } else if (code === "Tab") {
    keyName = "Tab";
  } else if (code === "Backquote") {
    keyName = "`";
  } else if (code === "Minus") {
    keyName = "-";
  } else if (code === "Equal") {
    keyName = "=";
  } else if (
    code === "ArrowUp" ||
    code === "ArrowDown" ||
    code === "ArrowLeft" ||
    code === "ArrowRight"
  ) {
    keyName = code.replace("Arrow", "");
  }

  if (!keyName) return null;
  if (mods.length === 0 && !/^F([1-9]|1[0-2])$/.test(keyName)) {
    return null;
  }
  return [...mods, keyName].join("+");
}

export const SettingsView: React.FC = () => {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [recording, setRecording] = useState<ShortcutField | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    invoke<AppSettings>("get_settings").then(setSettings);
    const unlisten = listen<AppSettings>("settings-updated", (ev) => {
      setSettings(ev.payload);
    });
    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  const applySettings = async (next: AppSettings) => {
    setSaving(true);
    setError(null);
    try {
      const saved = await invoke<AppSettings>("update_settings", { settings: next });
      setSettings(saved);
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setSaving(false);
    }
  };

  useEffect(() => {
    if (!recording || !settings) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecording(null);
        return;
      }
      const formatted = formatKeyEvent(e);
      if (!formatted) return;
      setRecording(null);
      applySettings({ ...settings, [recording]: formatted });
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [recording, settings]);

  if (!settings) return null;

  const renderKeycaps = (combo: string) =>
    combo.split("+").map((part, idx) => (
      <React.Fragment key={`${part}-${idx}`}>
        {idx > 0 && <span className="settings-plus">+</span>}
        <kbd className="settings-kbd">{part.trim()}</kbd>
      </React.Fragment>
    ));

  return (
    <div className="settings-window">
      <div className="settings-header" data-tauri-drag-region>
        <div className="settings-brand" data-tauri-drag-region>
          <img className="editor-logo" src={appLogo} alt="SnapHanger" />
          <span>SnapHanger</span>
        </div>
        <button
          className="editor-close-btn"
          onClick={() => getCurrentWindow().close()}
          title="Close"
        >
          <X size={15} />
        </button>
      </div>

      <div className="settings-body">
        <div className={`settings-status-card ${settings.active ? "is-active" : "is-paused"}`}>
          <div className="settings-status-info">
            <div className="settings-status-title">
              <span className="settings-dot" />
              <span>{settings.active ? "Active" : "Deactivated"}</span>
            </div>
            <div className="settings-status-sub">
              {settings.active
                ? "Shortcuts & capture watching are running"
                : "Shortcuts & capture watching are paused"}
            </div>
          </div>
          <button
            className={`settings-power-btn ${settings.active ? "active" : ""}`}
            disabled={saving}
            onClick={() => applySettings({ ...settings, active: !settings.active })}
          >
            <Power size={14} />
            <span>{settings.active ? "Deactivate" : "Activate"}</span>
          </button>
        </div>

        <div className="settings-section">
          <div className="settings-section-head">
            <span className="settings-section-title">
              <Keyboard size={14} /> Shortcut Keys
            </span>
            <button
              className="settings-reset-btn"
              disabled={saving}
              onClick={() =>
                applySettings({
                  ...settings,
                  toggleShortcut: DEFAULT_TOGGLE,
                  searchShortcut: DEFAULT_SEARCH,
                })
              }
              title="Reset shortcuts to defaults"
            >
              <RotateCcw size={12} /> Reset
            </button>
          </div>

          <div className="settings-row">
            <div>
              <div className="settings-row-label">Show / Hide Line</div>
              <div className="settings-row-sub">Slide the clothesline in or out</div>
            </div>
            <button
              className={`settings-shortcut-btn ${recording === "toggleShortcut" ? "recording" : ""}`}
              onClick={() => {
                setError(null);
                setRecording(recording === "toggleShortcut" ? null : "toggleShortcut");
              }}
              title="Click and press new shortcut keys"
            >
              {recording === "toggleShortcut" ? (
                <span className="settings-recording-text">Press keys...</span>
              ) : (
                renderKeycaps(settings.toggleShortcut)
              )}
            </button>
          </div>

          <div className="settings-row">
            <div>
              <div className="settings-row-label">Search Line</div>
              <div className="settings-row-sub">Reveal line &amp; focus search bar</div>
            </div>
            <button
              className={`settings-shortcut-btn ${recording === "searchShortcut" ? "recording" : ""}`}
              onClick={() => {
                setError(null);
                setRecording(recording === "searchShortcut" ? null : "searchShortcut");
              }}
              title="Click and press new shortcut keys"
            >
              {recording === "searchShortcut" ? (
                <span className="settings-recording-text">Press keys...</span>
              ) : (
                renderKeycaps(settings.searchShortcut)
              )}
            </button>
          </div>

          {error && <div className="settings-error">{error}</div>}
        </div>

        <div className="settings-section">
          <div className="settings-section-title">Hang What You Copy</div>
          <div className="settings-toggles">
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.hangCopiedImages}
                onChange={(e) =>
                  applySettings({ ...settings, hangCopiedImages: e.target.checked })
                }
              />
              <span>Images</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.hangCopiedText}
                onChange={(e) =>
                  applySettings({ ...settings, hangCopiedText: e.target.checked })
                }
              />
              <span>Text</span>
            </label>
            <label className="settings-check">
              <input
                type="checkbox"
                checked={settings.hangCopiedLinks}
                onChange={(e) =>
                  applySettings({ ...settings, hangCopiedLinks: e.target.checked })
                }
              />
              <span>Links</span>
            </label>
          </div>
        </div>
      </div>
    </div>
  );
};
