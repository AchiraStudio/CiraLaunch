import { FolderOpen } from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type { ExecutionMethod } from "../../types/game";
import { Button } from "../ui/Button";
import { Field, Segmented, Switch, TextInput } from "../ui/controls";
import { cn } from "../../lib/utils";

const OPTIONS: { value: ExecutionMethod; label: string; desc: string }[] = [
    { value: "direct", label: "Direct launch", desc: "Starts the executable and tracks its process. Right for most PC games." },
    { value: "vodka", label: "VODKA (Xbox Series X|S)", desc: "Runs game_scarlett_master.exe directly via vodka.exe --execute with auto-detected LARP runtimes and saves." },
    { value: "official_steam", label: "Steam (steam://)", desc: "Launches through Steam so DRM applies. Playtime attaches once the game loads." },
    { value: "unreal_engine", label: "Unreal Engine", desc: "Ignores the bootstrap exe and attaches to the real Win64-Shipping.exe." },
    { value: "auto_launcher", label: "Launcher, then game", desc: "Starts the launcher, waits 5 seconds, then starts the game." },
    { value: "manual_launcher", label: "Launcher only", desc: "Starts the launcher; you click Play. The game is detected automatically." },
];

/** Helpers to read/update per-game VODKA overrides stored cleanly inside launchArgs. */
function parseVodkaArgs(raw: string) {
    const tokens = raw.trim().split(/\s+/).filter(Boolean);
    let consoleProfile = "";
    let prepareMode = "";
    let resolution = "";
    let fps = "";
    let ultrawide: "" | "on" | "off" = "";
    const rest: string[] = [];

    for (let i = 0; i < tokens.length; i++) {
        const t = tokens[i];
        if (t === "--console" && i + 1 < tokens.length) { consoleProfile = tokens[++i]; }
        else if (t === "--prepare-mode" && i + 1 < tokens.length) { prepareMode = tokens[++i]; }
        else if ((t === "--res" || t === "--resolution") && i + 1 < tokens.length) { resolution = tokens[++i]; }
        else if ((t === "--fps" || t === "--frame-rate") && i + 1 < tokens.length) { fps = tokens[++i]; }
        else if (t === "--ultrawide") { ultrawide = "on"; }
        else if (t === "--no-ultrawide") { ultrawide = "off"; }
        else { rest.push(t); }
    }
    return { consoleProfile, prepareMode, resolution, fps, ultrawide, rest };
}

function buildVodkaArgs(p: ReturnType<typeof parseVodkaArgs>): string {
    const out: string[] = [];
    if (p.consoleProfile) out.push("--console", p.consoleProfile);
    if (p.prepareMode) out.push("--prepare-mode", p.prepareMode);
    if (p.ultrawide === "on") out.push("--ultrawide");
    else if (p.ultrawide === "off") out.push("--no-ultrawide");
    if (p.resolution && p.ultrawide !== "on") out.push("--res", p.resolution);
    if (p.fps) out.push("--fps", p.fps);
    out.push(...p.rest);
    return out.join(" ");
}

export function ExecutionMethodSettings({
    executionMethod, setExecutionMethod, launcherPath, setLauncherPath, launchArgs, setLaunchArgs,
}: {
    executionMethod: ExecutionMethod | string;
    setExecutionMethod: (v: ExecutionMethod) => void;
    launcherPath: string;
    setLauncherPath: (v: string) => void;
    launchArgs?: string;
    setLaunchArgs?: (v: string) => void;
}) {
    const needsLauncher = executionMethod === "auto_launcher" || executionMethod === "manual_launcher";
    const isVodka = executionMethod === "vodka";
    const vodka = parseVodkaArgs(launchArgs ?? "");

    const patchVodka = (patch: Partial<ReturnType<typeof parseVodkaArgs>>) => {
        if (!setLaunchArgs) return;
        setLaunchArgs(buildVodkaArgs({ ...vodka, ...patch }));
    };

    return (
        <div className="space-y-4">
            <div className="grid gap-2">
                {OPTIONS.map((o) => {
                    const active = executionMethod === o.value;
                    return (
                        <button
                            key={o.value}
                            type="button"
                            onClick={() => setExecutionMethod(o.value)}
                            aria-pressed={active}
                            className={cn(
                                "flex items-start gap-3 rounded-[2px] border p-3.5 text-left transition-colors",
                                active
                                    ? "border-select-bg bg-select-bg text-select-fg"
                                    : "border-line hover:border-line-strong hover:bg-white/[0.04]",
                            )}
                        >
                            <span
                                className={cn(
                                    "mt-0.5 grid h-4 w-4 shrink-0 place-items-center rounded-[1px] border",
                                    active ? "border-select-fg bg-select-fg" : "border-line-strong",
                                )}
                            >
                                {active && <span className="h-1.5 w-1.5 rounded-[1px] bg-select-bg" />}
                            </span>
                            <span>
                                <span className={cn("block font-display text-sm font-bold uppercase tracking-[0.09em]", active ? "text-select-fg" : "text-fg")}>
                                    {o.label}
                                </span>
                                <span className={cn("mt-0.5 block text-xs leading-relaxed", active ? "text-select-fg/75" : "text-fg-mute")}>
                                    {o.desc}
                                </span>
                            </span>
                        </button>
                    );
                })}
            </div>

            {needsLauncher && (
                <Field label="Launcher executable">
                    <div className="flex gap-2">
                        <TextInput mono value={launcherPath} onChange={(e) => setLauncherPath(e.target.value)} placeholder="C:\Games\Launcher.exe" />
                        <Button variant="secondary" icon={<FolderOpen size={15} />} onClick={async () => {
                            const r = await openDialog({ multiple: false, filters: [{ name: "Executables", extensions: ["exe"] }] }).catch(() => null);
                            if (typeof r === "string") setLauncherPath(r);
                        }}>Browse</Button>
                    </div>
                </Field>
            )}

            {isVodka && (
                <div className="space-y-4 rounded-[2px] border border-line-strong bg-black/25 p-4">
                    <Field
                        label="VODKA binary override (optional)"
                        hint="Leave blank to use the global vodka.exe path from Settings → General. Runtime folders (dlss, streamline, mfg, fsr) and launcher-config.json data/cache dirs are detected automatically."
                    >
                        <div className="flex gap-2">
                            <TextInput mono value={launcherPath} onChange={(e) => setLauncherPath(e.target.value)} placeholder="C:\VODKA\vodka.exe (uses global default if empty)" />
                            <Button variant="secondary" icon={<FolderOpen size={15} />} onClick={async () => {
                                const r = await openDialog({ multiple: false, filters: [{ name: "Executables", extensions: ["exe"] }] }).catch(() => null);
                                if (typeof r === "string") setLauncherPath(r);
                            }}>Browse</Button>
                        </div>
                    </Field>

                    {setLaunchArgs && (
                        <>
                            <div className="grid gap-4 sm:grid-cols-2">
                                <Field label="Console profile">
                                    <Segmented
                                        size="sm"
                                        value={vodka.consoleProfile || "default"}
                                        onChange={(v) => patchVodka({ consoleProfile: v === "default" ? "" : v })}
                                        options={[
                                            { value: "default", label: "Global" },
                                            { value: "series-s", label: "Series S" },
                                            { value: "series-x", label: "Series X" },
                                        ]}
                                    />
                                </Field>

                                <Field label="Shader prepare mode">
                                    <Segmented
                                        size="sm"
                                        value={vodka.prepareMode || "default"}
                                        onChange={(v) => patchVodka({ prepareMode: v === "default" ? "" : v })}
                                        options={[
                                            { value: "default", label: "Global" },
                                            { value: "fast", label: "Fast" },
                                            { value: "balanced", label: "Balanced" },
                                            { value: "full", label: "Full" },
                                        ]}
                                    />
                                </Field>
                            </div>

                            <div className="grid gap-4 sm:grid-cols-3">
                                <Field label="Resolution override">
                                    <select
                                        value={vodka.resolution}
                                        disabled={vodka.ultrawide === "on"}
                                        onChange={(e) => patchVodka({ resolution: e.target.value })}
                                        className="h-9 w-full !py-0 text-[13px] disabled:opacity-45"
                                    >
                                        <option value="">Global default</option>
                                        <option value="1280x720">1280×720</option>
                                        <option value="1920x1080">1920×1080</option>
                                        <option value="2560x1440">2560×1440</option>
                                        <option value="3840x2160">3840×2160 (4K)</option>
                                    </select>
                                </Field>

                                <Field label="Frame rate override">
                                    <select
                                        value={vodka.fps}
                                        onChange={(e) => patchVodka({ fps: e.target.value })}
                                        className="h-9 w-full !py-0 text-[13px]"
                                    >
                                        <option value="">Global default</option>
                                        <option value="30">30 FPS</option>
                                        <option value="60">60 FPS</option>
                                        <option value="120">120 FPS</option>
                                    </select>
                                </Field>

                                <Field label="Ultrawide">
                                    <div className="flex h-9 items-center gap-2.5">
                                        <Switch
                                            checked={vodka.ultrawide === "on"}
                                            onChange={(v) => patchVodka({ ultrawide: v ? "on" : "", resolution: v ? "" : vodka.resolution })}
                                            label="Ultrawide override"
                                        />
                                        <span className="text-xs text-fg-mute">{vodka.ultrawide === "on" ? "Enabled (LARP_ULTRAWIDE=1)" : "Use global"}</span>
                                    </div>
                                </Field>
                            </div>
                        </>
                    )}
                </div>
            )}
        </div>
    );
}
