import React, { useState, useRef, useEffect } from "react";
import { X, Check, Palette, Sliders, Zap, Pin, Sparkles, Monitor, ChevronDown, Disc, Info, User, Github, ExternalLink, Puzzle, Download, FolderOpen, RotateCw, RefreshCw } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { check as checkAppUpdate, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { usePlayerStore } from "../stores/playerStore";
import { setAlwaysOnTop } from "../utils/window";
import {
  checkChavoshKhanPlugin,
  downloadChavoshKhanPlugin,
  installChavoshKhanFromPath,
  getChavoshKhanReleaseUrl,
  type ChavoshKhanEdition,
  type PluginStatus,
} from "../utils/lyricsService";
import { isTauri } from "../utils/browserAudio";
import SarvButton from "./sarv/SarvButton";

const SARV_THEMES = [
  { id: "persian-dark", name: "Persian Dark", dot: "#0066a4" },
  { id: "persian-light", name: "Persian Light", dot: "#0066a4" },
  { id: "cyberpunk", name: "Cyberpunk Neon", dot: "#00f0ff" },
  { id: "tokyo-midnight", name: "Karaj Midnight", dot: "#8b5cf6" },
  { id: "ocean-abyss", name: "Persian Gulf", dot: "#06b6d4" },
  { id: "emerald", name: "Emerald Forest", dot: "#10b981" },
  { id: "royal-purple", name: "Royal Purple", dot: "#a855f7" },
  { id: "crimson", name: "Crimson Velvet", dot: "#f43f5e" },
  { id: "coffee-roast", name: "Coffee Roast", dot: "#d97706" },
  { id: "sunset", name: "Robat Karim Sunset", dot: "#ff5e36" },
  { id: "matcha", name: "Matcha Blossom", dot: "#15803d" },
  { id: "nordic", name: "Nordic Glacier", dot: "#0284c7" },
  { id: "rose-gold", name: "Rose Gold", dot: "#e11d48" },
  { id: "persian-dark-sharp", name: "Persian Dark Sharp", dot: "#0066a4" },
  { id: "persian-light-sharp", name: "Persian Light Sharp", dot: "#0066a4" },
];

interface SwitchProps {
  checked: boolean;
  onChange: (val: boolean) => void;
  disabled?: boolean;
}

function SarvSwitch({ checked, onChange, disabled }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className="w-12 h-6.5 rounded-full relative transition-all duration-300 shrink-0 cursor-pointer p-0.5 border"
      style={{
        background: checked
          ? "var(--primary, var(--theme-color-primary, #0066a4))"
          : "color-mix(in oklab, var(--theme-color-base-content, #fff) 12%, transparent)",
        borderColor: checked
          ? "var(--primary, var(--theme-color-primary, #0066a4))"
          : "color-mix(in oklab, var(--theme-color-base-content, #fff) 18%, transparent)",
        boxShadow: checked
          ? "0 0 12px color-mix(in oklab, var(--primary, var(--theme-color-primary, #0066a4)) 50%, transparent)"
          : "none",
      }}
    >
      <div
        className="w-5 h-5 rounded-full shadow-md transition-transform duration-300"
        style={{
          background: checked ? "var(--theme-color-primary-content, #ffffff)" : "var(--theme-color-base-content, #ffffff)",
          transform: checked ? "translateX(22px)" : "translateX(1px)",
        }}
      />
    </button>
  );
}

export function SettingsModal() {
  const settings = usePlayerStore((s) => s.settings);
  const updateSettings = usePlayerStore((s) => s.updateSettings);
  const setShowSettings = usePlayerStore((s) => s.setShowSettings);
  const alwaysOnTop = usePlayerStore((s) => s.alwaysOnTop);
  const toggleAlwaysOnTop = usePlayerStore((s) => s.toggleAlwaysOnTop);
  const playerStyle = usePlayerStore((s) => s.playerStyle);
  const setPlayerStyle = usePlayerStore((s) => s.setPlayerStyle);

  const [themeDropdownOpen, setThemeDropdownOpen] = useState(false);
  const dropdownRef = useRef<HTMLDivElement | null>(null);

  const [pluginStatus, setPluginStatus] = useState<PluginStatus | null>(null);
  const [pluginEdition, setPluginEdition] = useState<ChavoshKhanEdition>("pro");
  const [pluginBusy, setPluginBusy] = useState(false);
  const [pluginMessage, setPluginMessage] = useState<string | null>(null);
  const [pluginError, setPluginError] = useState<string | null>(null);
  const [pluginUrl, setPluginUrl] = useState(() => getChavoshKhanReleaseUrl("pro"));

  // In-app auto-updater state
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateInstalling, setUpdateInstalling] = useState(false);
  const [availableUpdate, setAvailableUpdate] = useState<Update | null>(null);
  const [updateStatusMsg, setUpdateStatusMsg] = useState<string | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    checkChavoshKhanPlugin()
      .then((status) => {
        setPluginStatus(status);
        const preferred: ChavoshKhanEdition =
          status.model_edition === "ultra"
            ? "ultra"
            : status.model_edition === "lite"
            ? "lite"
            : "pro";
        setPluginEdition(preferred);
        const url =
          preferred === "ultra"
            ? status.default_url_ultra || getChavoshKhanReleaseUrl("ultra")
            : preferred === "pro"
            ? status.default_url_pro || getChavoshKhanReleaseUrl("pro")
            : status.default_url_lite || getChavoshKhanReleaseUrl("lite");
        setPluginUrl(url);
      })
      .catch(() => setPluginStatus(null));
  }, []);

  const handleSelectEdition = (edition: ChavoshKhanEdition) => {
    setPluginEdition(edition);
    const url =
      edition === "ultra"
        ? pluginStatus?.default_url_ultra || getChavoshKhanReleaseUrl("ultra")
        : edition === "pro"
        ? pluginStatus?.default_url_pro || getChavoshKhanReleaseUrl("pro")
        : pluginStatus?.default_url_lite || getChavoshKhanReleaseUrl("lite");
    setPluginUrl(url);
  };

  const handleCheckForUpdates = async () => {
    if (!isTauri() || updateChecking) return;
    setUpdateChecking(true);
    setUpdateError(null);
    setUpdateStatusMsg(null);
    try {
      const update = await checkAppUpdate();
      if (update) {
        setAvailableUpdate(update);
        setUpdateStatusMsg(
          `New version v${update.version} is available! / نسخه جدید v${update.version} آماده است.`
        );
      } else {
        setAvailableUpdate(null);
        setUpdateStatusMsg("You are on the latest version. / آخرین نسخه نصب است.");
      }
    } catch (err) {
      setUpdateError(
        err instanceof Error ? err.message : "Failed to check for updates."
      );
    } finally {
      setUpdateChecking(false);
    }
  };

  const handleInstallUpdate = async () => {
    if (!availableUpdate || updateInstalling) return;
    setUpdateInstalling(true);
    setUpdateError(null);
    setUpdateStatusMsg("Downloading update... / در حال دانلود آپدیت...");
    try {
      let downloaded = 0;
      let total = 0;
      await availableUpdate.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          if (total > 0) {
            const pct = Math.min(100, Math.round((downloaded / total) * 100));
            setUpdateStatusMsg(`Downloading update... ${pct}%`);
          }
        } else if (event.event === "Finished") {
          setUpdateStatusMsg("Installing & restarting... / در حال نصب و راه‌اندازی مجدد...");
        }
      });
      await relaunch();
    } catch (err) {
      setUpdateError(
        err instanceof Error ? err.message : "Update installation failed."
      );
      setUpdateInstalling(false);
    }
  };

  const handleDownloadPlugin = async () => {
    setPluginBusy(true);
    setPluginError(null);
    setPluginMessage("در حال دانلود و نصب چاووش‌خوان...");
    try {
      const status = await downloadChavoshKhanPlugin(pluginUrl);
      setPluginStatus(status);
      setPluginMessage("چاووش‌خوان با موفقیت نصب شد.");
    } catch (err) {
      setPluginError(err instanceof Error ? err.message : String(err));
      setPluginMessage(null);
    } finally {
      setPluginBusy(false);
    }
  };

  const handleImportPlugin = async () => {
    setPluginError(null);
    setPluginMessage(null);
    try {
      const selected = await open({
        multiple: false,
        title: "انتخاب فایل یا پوشه افزونه چاووش‌خوان",
      });
      if (!selected || Array.isArray(selected)) return;
      setPluginBusy(true);
      setPluginMessage("در حال نصب از فایل محلی...");
      const status = await installChavoshKhanFromPath(selected);
      setPluginStatus(status);
      setPluginMessage("فایل افزونه با موفقیت وارد شد.");
    } catch (err) {
      setPluginError(err instanceof Error ? err.message : String(err));
      setPluginMessage(null);
    } finally {
      setPluginBusy(false);
    }
  };

  const currentTheme =
    SARV_THEMES.find((t) => t.id === settings.theme) || SARV_THEMES[0];

  useEffect(() => {
    function handleClickOutside(e: MouseEvent) {
      if (dropdownRef.current && !dropdownRef.current.contains(e.target as Node)) {
        setThemeDropdownOpen(false);
      }
    }
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  const handleTogglePin = async () => {
    const nextVal = !alwaysOnTop;
    toggleAlwaysOnTop();
    await setAlwaysOnTop(nextVal);
  };

  return (
    <div
      className="absolute inset-0 z-50 flex items-center justify-center p-6 bg-black/60 backdrop-blur-md select-none animate-fadeIn"
      onClick={() => setShowSettings(false)}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="sarv-card w-full max-w-lg max-h-[88vh] flex flex-col overflow-hidden shadow-2xl border border-base-content/10"
        style={{
          background:
            "color-mix(in oklab, var(--theme-color-base-500, #141620) 78%, var(--theme-color-base, #07080c))",
          backdropFilter: "blur(36px)",
          WebkitBackdropFilter: "blur(36px)",
          color: "var(--theme-color-base-content, #ffffff)",
        }}
      >
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-base-content/10 shrink-0">
          <div className="flex items-center gap-3">
            <div
              className="w-8 h-8 rounded-xl flex items-center justify-center shadow-inner"
              style={{
                background:
                  "color-mix(in oklab, var(--primary, var(--theme-color-primary, #0066a4)) 22%, transparent)",
              }}
            >
              <Palette
                size={16}
                style={{ color: "var(--primary, var(--theme-color-primary, #0066a4))" }}
              />
            </div>
            <div>
              <h2 className="text-sm font-bold tracking-wide text-base-content">
                Settings & Appearance
              </h2>
              <p className="text-[11px] text-neutral">Customize appearance, playback, and window behavior</p>
            </div>
          </div>
          <button
            onClick={() => setShowSettings(false)}
            className="w-8 h-8 rounded-xl flex items-center justify-center hover:bg-base-content/10 text-neutral hover:text-base-content transition-colors cursor-pointer"
          >
            <X size={16} />
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 overflow-y-auto px-6 py-5 space-y-5">
          {/* Themes Section - Compact Sarv UI Selector */}
          <section className="space-y-2.5">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Sparkles
                  size={14}
                  style={{ color: "var(--primary, var(--theme-color-primary, #0066a4))" }}
                />
                <h3 className="text-xs font-bold uppercase tracking-wider text-base-content/85">
                  Color Theme
                </h3>
              </div>
              <span className="text-[11px] text-neutral font-mono">15 Sarv Themes</span>
            </div>

            {/* Compact Sarv UI Dropdown Selector */}
            <div className="relative" ref={dropdownRef}>
              <button
                type="button"
                onClick={() => setThemeDropdownOpen(!themeDropdownOpen)}
                className="w-full flex items-center justify-between p-3 rounded-2xl border transition-all cursor-pointer bg-base-content/[0.04] border-base-content/[0.1] hover:border-base-content/[0.2] hover:bg-base-content/[0.07]"
              >
                <div className="flex items-center gap-3 min-w-0">
                  <span
                    className="w-4 h-4 rounded-full shrink-0 shadow-md ring-2 ring-base-content/15"
                    style={{ background: currentTheme.dot }}
                  />
                  <div className="flex items-center gap-2 truncate">
                    <span className="text-xs font-bold text-base-content">
                      {currentTheme.name}
                    </span>
                  </div>
                </div>
                <ChevronDown
                  size={16}
                  className={`text-neutral shrink-0 transition-transform duration-200 ${
                    themeDropdownOpen ? "rotate-180 text-base-content" : ""
                  }`}
                />
              </button>

              {/* Theme Dropdown Menu */}
              {themeDropdownOpen && (
                <div
                  className="absolute left-0 right-0 top-full mt-2 z-50 p-1.5 rounded-2xl border shadow-2xl max-h-60 overflow-y-auto space-y-1 animate-fadeIn"
                  style={{
                    background:
                      "color-mix(in oklab, var(--theme-color-base-500, #141620) 92%, var(--theme-color-base, #07080c))",
                    borderColor:
                      "color-mix(in oklab, var(--theme-color-base-content, #fff) 14%, transparent)",
                    backdropFilter: "blur(24px)",
                  }}
                >
                  {SARV_THEMES.map((t) => {
                    const isSelected = settings.theme === t.id;
                    return (
                      <button
                        key={t.id}
                        type="button"
                        onClick={() => {
                          updateSettings({ theme: t.id });
                          setThemeDropdownOpen(false);
                        }}
                        className={`w-full flex items-center justify-between px-3 py-2 rounded-xl text-left transition-colors cursor-pointer ${
                          isSelected
                            ? "bg-[color-mix(in_oklab,var(--primary,var(--theme-color-primary,#0066a4))_18%,transparent)]"
                            : "hover:bg-base-content/[0.06]"
                        }`}
                      >
                        <div className="flex items-center gap-2.5 min-w-0">
                          <span
                            className="w-3.5 h-3.5 rounded-full shrink-0 shadow-sm ring-1 ring-base-content/20"
                            style={{ background: t.dot }}
                          />
                          <span
                            className="text-xs font-semibold truncate"
                            style={{
                              color: isSelected
                                ? "var(--primary, var(--theme-color-primary, #0066a4))"
                                : "var(--theme-color-base-content, #ffffff)",
                            }}
                          >
                            {t.name}
                          </span>
                        </div>
                        {isSelected && (
                          <Check
                            size={14}
                            style={{
                              color: "var(--primary, var(--theme-color-primary, #0066a4))",
                            }}
                          />
                        )}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </section>

          {/* Audio Engine & Crossfade Section */}
          <section className="space-y-3 pt-4 border-t border-base-content/10">
            <div className="flex items-center gap-2">
              <Sliders
                size={14}
                style={{ color: "var(--primary, var(--theme-color-primary, #0066a4))" }}
              />
              <h3 className="text-xs font-bold uppercase tracking-wider text-base-content/85">
                Playback Engine
              </h3>
            </div>

            {/* Crossfade Toggle */}
            <div className="flex items-center justify-between p-3.5 rounded-2xl bg-base-content/[0.03] border border-base-content/[0.08] hover:border-base-content/[0.14] transition-colors">
              <div className="min-w-0 pr-3">
                <div className="text-xs font-bold text-base-content">
                  Seamless Track Crossfade
                </div>
                <div className="text-[11px] text-neutral mt-0.5">
                  Smoothly fade and blend consecutive tracks in the queue
                </div>
              </div>
              <SarvSwitch
                checked={settings.crossfadeEnabled}
                onChange={(val) => updateSettings({ crossfadeEnabled: val })}
              />
            </div>

            {settings.crossfadeEnabled && (
              <div className="flex items-center justify-between p-3 rounded-xl bg-base-content/[0.02] border border-base-content/[0.06] animate-fadeIn">
                <span className="text-xs text-base-content/80">Crossfade Duration:</span>
                <div className="flex items-center gap-3">
                  <input
                    type="range"
                    min={1}
                    max={10}
                    value={settings.crossfadeDuration}
                    onChange={(e) =>
                      updateSettings({ crossfadeDuration: Number(e.target.value) })
                    }
                    className="w-32 cursor-pointer accent-[var(--primary,var(--theme-color-primary,#0066a4))]"
                  />
                  <span className="text-xs font-mono w-6 text-center text-base-content font-bold">
                    {settings.crossfadeDuration}s
                  </span>
                </div>
              </div>
            )}

            {/* Remix Mode Toggle */}
            <div className="flex items-center justify-between p-3.5 rounded-2xl bg-base-content/[0.03] border border-base-content/[0.08] hover:border-base-content/[0.14] transition-colors">
              <div className="min-w-0 pr-3">
                <div className="text-xs font-bold text-base-content flex items-center gap-1.5">
                  <Zap size={13} className="text-amber-400 fill-amber-400" />
                  Party Remix Engine
                </div>
                <div className="text-[11px] text-neutral mt-0.5">
                  Auto-mix energetic 30 to 50-second highlights for parties
                </div>
              </div>
              <SarvSwitch
                checked={settings.remixEnabled}
                onChange={(val) => updateSettings({ remixEnabled: val })}
              />
            </div>
          </section>

          {/* Window & Visual Settings */}
          <section className="space-y-3 pt-4 border-t border-base-content/10">
            <div className="flex items-center gap-2">
              <Monitor
                size={14}
                style={{ color: "var(--primary, var(--theme-color-primary, #0066a4))" }}
              />
              <h3 className="text-xs font-bold uppercase tracking-wider text-base-content/85">
                Window & Visuals
              </h3>
            </div>

            {/* Always on Top */}
            <div className="flex items-center justify-between p-3.5 rounded-2xl bg-base-content/[0.03] border border-base-content/[0.08] hover:border-base-content/[0.14] transition-colors">
              <div className="min-w-0 pr-3">
                <div className="text-xs font-bold text-base-content flex items-center gap-1.5">
                  <Pin
                    size={13}
                    style={{
                      color: alwaysOnTop
                        ? "var(--primary, var(--theme-color-primary, #0066a4))"
                        : "currentColor",
                    }}
                  />
                  Always on Top
                </div>
                <div className="text-[11px] text-neutral mt-0.5">
                  Keep Chavosh window floating on top of all applications
                </div>
              </div>
              <SarvSwitch checked={alwaysOnTop} onChange={handleTogglePin} />
            </div>

            {/* Dynamic Album Cover Sync */}
            <div className="flex items-center justify-between p-3.5 rounded-2xl bg-base-content/[0.03] border border-base-content/[0.08] hover:border-base-content/[0.14] transition-colors">
              <div className="min-w-0 pr-3">
                <div className="text-xs font-bold text-base-content">
                  Dynamic Album Art Color Sync
                </div>
                <div className="text-[11px] text-neutral mt-0.5">
                  Dynamically adapt UI accent colors to the current track's album cover
                </div>
              </div>
              <SarvSwitch
                checked={settings.coverTint}
                onChange={(val) => updateSettings({ coverTint: val })}
              />
            </div>

            {/* Turntable Disc Style (Vinyl vs CD) */}
            <div className="flex items-center justify-between p-3.5 rounded-2xl bg-base-content/[0.03] border border-base-content/[0.08] hover:border-base-content/[0.14] transition-colors">
              <div className="min-w-0 pr-3">
                <div className="text-xs font-bold text-base-content flex items-center gap-1.5">
                  <Disc
                    size={13}
                    style={{ color: "var(--primary, var(--theme-color-primary, #0066a4))" }}
                  />
                  Turntable Disc Style
                </div>
                <div className="text-[11px] text-neutral mt-0.5">
                  Choose between vinyl record (with tonearm) or compact disc (CD)
                </div>
              </div>
              <div className="flex items-center p-1 rounded-xl bg-base-content/[0.05] border border-base-content/[0.08] shrink-0">
                <button
                  type="button"
                  onClick={() => setPlayerStyle("vinyl")}
                  className={`px-3 py-1 rounded-lg text-xs font-bold transition-all cursor-pointer ${
                    playerStyle === "vinyl"
                      ? "bg-[var(--primary,var(--theme-color-primary,#0066a4))] text-white shadow-sm"
                      : "text-neutral hover:text-base-content"
                  }`}
                >
                  Vinyl
                </button>
                <button
                  type="button"
                  onClick={() => setPlayerStyle("cd")}
                  className={`px-3 py-1 rounded-lg text-xs font-bold transition-all cursor-pointer ${
                    playerStyle === "cd"
                      ? "bg-[var(--primary,var(--theme-color-primary,#0066a4))] text-white shadow-sm"
                      : "text-neutral hover:text-base-content"
                  }`}
                >
                  CD
                </button>
              </div>
            </div>
          </section>

          {/* Plugins Section - Chavosh-Khan */}
          <section className="space-y-3 pt-4 border-t border-base-content/10">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Puzzle
                  size={14}
                  style={{ color: "var(--primary, var(--theme-color-primary, #0066a4))" }}
                />
                <h3 className="text-xs font-bold uppercase tracking-wider text-base-content/85">
                  Plugins / افزونه‌ها
                </h3>
              </div>
              <span className="text-[11px] font-bold text-neutral">
                {pluginStatus?.installed && pluginStatus?.model_installed
                  ? `Installed (${
                      pluginStatus.model_edition === "ultra"
                        ? "Whisper Turbo"
                        : pluginStatus.model_edition === "pro"
                        ? "FP32 Pro"
                        : pluginStatus.model_edition === "lite"
                        ? "int8 Lite"
                        : "Custom"
                    }) / نصب شده`
                  : pluginStatus?.installed
                  ? "Binary only / فقط باینری"
                  : "Not installed / نصب نشده"}
              </span>
            </div>

            <div className="p-3.5 rounded-2xl bg-base-content/[0.03] border border-base-content/[0.08] space-y-3">
              <div>
                <div className="text-xs font-bold text-base-content">
                  Chavosh-Khan (چاووش‌خوان)
                </div>
                <div className="text-[11px] text-neutral mt-0.5">
                  Offline AI lyrics generator (.lrc) — Shenava-Rizeh v1.6 &amp; Whisper Turbo / تولید آفلاین لیریک
                </div>
              </div>

              {/* Model Edition Selector: Lite (int8), Pro (FP32), Ultra (Whisper Turbo) */}
              <div className="grid grid-cols-3 gap-2">
                <button
                  type="button"
                  onClick={() => handleSelectEdition("lite")}
                  disabled={pluginBusy}
                  className={`p-2 rounded-xl border text-left transition-all cursor-pointer ${
                    pluginEdition === "lite"
                      ? "border-[var(--primary,#0066a4)] bg-[color-mix(in_oklab,var(--primary,#0066a4)_14%,transparent)]"
                      : "border-base-content/10 bg-base-content/[0.03] hover:border-base-content/20"
                  }`}
                >
                  <div className="text-[11px] font-bold text-base-content">Lite (int8)</div>
                  <div className="text-[9.5px] text-neutral mt-0.5">~67 MB · سبک</div>
                </button>

                <button
                  type="button"
                  onClick={() => handleSelectEdition("pro")}
                  disabled={pluginBusy}
                  className={`p-2 rounded-xl border text-left transition-all cursor-pointer ${
                    pluginEdition === "pro"
                      ? "border-[var(--primary,#0066a4)] bg-[color-mix(in_oklab,var(--primary,#0066a4)_14%,transparent)]"
                      : "border-base-content/10 bg-base-content/[0.03] hover:border-base-content/20"
                  }`}
                >
                  <div className="text-[11px] font-bold text-base-content">Pro (FP32)</div>
                  <div className="text-[9.5px] text-neutral mt-0.5">~234 MB · دقیق</div>
                </button>

                <button
                  type="button"
                  onClick={() => handleSelectEdition("ultra")}
                  disabled={pluginBusy}
                  className={`p-2 rounded-xl border text-left transition-all cursor-pointer ${
                    pluginEdition === "ultra"
                      ? "border-[var(--primary,#0066a4)] bg-[color-mix(in_oklab,var(--primary,#0066a4)_14%,transparent)]"
                      : "border-base-content/10 bg-base-content/[0.03] hover:border-base-content/20"
                  }`}
                >
                  <div className="text-[11px] font-bold text-base-content">Ultra (Whisper)</div>
                  <div className="text-[9.5px] text-neutral mt-0.5">~540 MB · مداحی/اکو</div>
                </button>
              </div>

              <input
                type="text"
                dir="ltr"
                value={pluginUrl}
                onChange={(e) => setPluginUrl(e.target.value)}
                placeholder="https://github.com/.../chavosh-khan.zip"
                className="input input-primary w-full text-[11px] h-8 px-2.5 rounded-lg bg-base-content/[0.06] border border-base-content/10 font-mono"
              />

              <div className="flex flex-wrap items-center gap-2">
                <SarvButton
                  variant="primary"
                  size="sm"
                  onClick={handleDownloadPlugin}
                  disabled={pluginBusy || !isTauri()}
                  icon={
                    pluginBusy ? (
                      <RotateCw size={12} className="animate-spin" />
                    ) : (
                      <Download size={12} />
                    )
                  }
                >
                  Download from GitHub / دانلود
                </SarvButton>

                <SarvButton
                  variant="soft"
                  styleType="soft"
                  size="sm"
                  onClick={handleImportPlugin}
                  disabled={pluginBusy || !isTauri()}
                  icon={<FolderOpen size={12} />}
                >
                  Import Manually / وارد کردن دستی
                </SarvButton>
              </div>

              {pluginMessage && (
                <p className="text-[11px] text-emerald-400">{pluginMessage}</p>
              )}
              {pluginError && (
                <p className="text-[11px] text-red-400">{pluginError}</p>
              )}

              <div className="flex items-center justify-between pt-2 border-t border-base-content/10">
                <div className="min-w-0 pr-3">
                  <div className="text-xs font-bold text-base-content">
                    Embed lyrics into audio file / جاسازی لیریک در فایل آهنگ
                  </div>
                  <div className="text-[11px] text-neutral mt-0.5">
                    Falls back to saving a .lrc file next to the track / در صورت خطا، فایل .lrc کنار آهنگ ذخیره می‌شود
                  </div>
                </div>
                <SarvSwitch
                  checked={settings.embedGeneratedLyrics ?? true}
                  onChange={(val) => updateSettings({ embedGeneratedLyrics: val })}
                />
              </div>
            </div>
          </section>

          {/* About & Developer Section */}
          <section className="space-y-3 pt-2 border-t border-base-content/10">
            <div className="flex items-center gap-2">
              <Info
                size={14}
                style={{ color: "var(--primary, var(--theme-color-primary, #0066a4))" }}
              />
              <h3 className="text-xs font-bold uppercase tracking-wider text-base-content/85">
                About & Developer
              </h3>
            </div>

            <div className="p-4 rounded-2xl bg-base-content/[0.04] border border-base-content/[0.08] flex flex-col gap-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2.5">
                  <div className="w-8 h-8 rounded-xl bg-[var(--primary,var(--theme-color-primary,#0066a4))]/15 flex items-center justify-center text-[var(--primary,var(--theme-color-primary,#0066a4))]">
                    <User size={16} />
                  </div>
                  <div>
                    <div className="text-xs font-bold text-base-content">
                      MJ Bakhshi
                    </div>
                    <div className="text-[10px] text-neutral">
                      Creator & Lead Developer
                    </div>
                  </div>
                </div>

                <span className="text-[11px] font-mono font-bold px-2.5 py-0.5 rounded-full bg-base-content/[0.08] text-base-content">
                  v1.1.1
                </span>
              </div>

              {/* In-App Updater */}
              {isTauri() && (
                <div className="pt-2 border-t border-base-content/5 space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[11px] text-neutral">
                      App Updates / بروزرسانی برنامه
                    </span>
                    <div className="flex items-center gap-2">
                      {availableUpdate ? (
                        <SarvButton
                          variant="primary"
                          size="xs"
                          onClick={handleInstallUpdate}
                          disabled={updateInstalling}
                          icon={
                            updateInstalling ? (
                              <RotateCw size={11} className="animate-spin" />
                            ) : (
                              <Download size={11} />
                            )
                          }
                        >
                          {updateInstalling
                            ? "Installing..."
                            : `Install v${availableUpdate.version}`}
                        </SarvButton>
                      ) : (
                        <SarvButton
                          variant="soft"
                          styleType="soft"
                          size="xs"
                          onClick={handleCheckForUpdates}
                          disabled={updateChecking}
                          icon={
                            <RefreshCw
                              size={11}
                              className={updateChecking ? "animate-spin" : ""}
                            />
                          }
                        >
                          {updateChecking ? "Checking..." : "Check / بررسی"}
                        </SarvButton>
                      )}
                    </div>
                  </div>
                  {updateStatusMsg && (
                    <p className="text-[11px] text-emerald-400">{updateStatusMsg}</p>
                  )}
                  {updateError && (
                    <p className="text-[11px] text-red-400">{updateError}</p>
                  )}
                </div>
              )}

              <div className="flex items-center justify-between pt-2 border-t border-base-content/5">
                <span className="text-[11px] text-neutral">GitHub Repository</span>
                <a
                  href="https://github.com/mjb4khshi/Chavosh"
                  target="_blank"
                  rel="noopener noreferrer"
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-base-content/[0.06] hover:bg-base-content/[0.12] text-xs font-bold text-base-content transition-colors cursor-pointer border border-base-content/10"
                >
                  <Github size={13} />
                  <span>mjb4khshi/Chavosh</span>
                  <ExternalLink size={11} className="opacity-60" />
                </a>
              </div>
            </div>
          </section>
        </div>
      </div>
    </div>
  );
}