import { useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { FolderOpen, Gamepad2, Hash, Sparkles, ChevronLeft, Activity, CheckCircle2, Globe } from "lucide-react";
import { useUiStore } from "../../store/uiStore";
import { useGameStore } from "../../store/gameStore";
import { call, errMsg } from "../../lib/tauri";
import { fetchSteamMetadata, steamArtwork, steamToFields } from "../../services/steamService";
import { findSteamAppId, type UniversalMetadataItem } from "../../services/metadataService";
import type { ExecutionMethod, NewGame } from "../../types/game";
import { ExecutionMethodSettings } from "../game/ExecutionMethodSettings";
import { MetadataSearchPanel } from "./MetadataSearchPanel";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/Button";
import { Badge, Field, ProgressBar, TextInput } from "../ui/controls";
import { Spinner } from "../ui/Spinner";
import { cn } from "../../lib/utils";

type Step = "pick" | "details" | "metadata" | "confirm";
const STEPS: Step[] = ["pick", "details", "metadata", "confirm"];
const STEP_LABEL: Record<Step, string> = { pick: "Choose executable", details: "Game details", metadata: "Artwork & info", confirm: "Review" };

interface ScanResult {
    executable_path: string; guessed_title: string; install_dir: string; crack_type: string; app_id: string;
    achievements_ini?: string; achievements_json?: string; achievements_xml?: string;
    store_id?: string | null; emulator_files: string[];
}

interface Meta {
    sourceLabel: string;
    title: string;
    description: string;
    developer: string;
    publisher: string;
    releaseDate: string;
    genre: string;
    cover: string;
    background: string;
    logo: string;
    metacritic: number | null;
    rating: number | null;
    platforms: string | null;
    steamAppId: number | null;
}

export function AddGameModal() {
    const setOpen = useUiStore((s) => s.setAddGameOpen);
    const [step, setStep] = useState<Step>("pick");
    const [busy, setBusy] = useState<"" | "scan" | "steam" | "import">("");

    const [exePath, setExePath] = useState("");
    const [installDir, setInstallDir] = useState("");
    const [title, setTitle] = useState("");
    const [launchArgs, setLaunchArgs] = useState("");
    const [method, setMethod] = useState<ExecutionMethod>("direct");
    const [launcherPath, setLauncherPath] = useState("");
    const [showAdvanced, setShowAdvanced] = useState(false);
    const [crack, setCrack] = useState<string | null>(null);
    const [appId, setAppId] = useState("");
    const [achPath, setAchPath] = useState<string | null>(null);
    const [scan, setScan] = useState<ScanResult | null>(null);

    const [meta, setMeta] = useState<Meta | null>(null);
    const [applyMeta, setApplyMeta] = useState(true);

    const close = () => setOpen(false);

    const loadSteam = async (id: string, quiet = false) => {
        if (!id.trim()) return false;
        setBusy("steam");
        try {
            const data = await fetchSteamMetadata(id.trim());
            const f = steamToFields(data);
            const art = await steamArtwork(id.trim(), data.header_image);
            setMeta({
                sourceLabel: "Steam",
                title: f.title,
                description: f.description,
                developer: f.developer,
                publisher: f.publisher,
                releaseDate: f.releaseDate,
                genre: f.genre,
                cover: art.cover,
                background: art.background,
                logo: art.logo,
                metacritic: data.metacritic?.score ?? null,
                rating: null,
                platforms: "PC",
                steamAppId: parseInt(id.trim(), 10) || null,
            });
            if (f.title) setTitle(f.title);
            return true;
        } catch {
            if (!quiet) toast.error("Couldn't find that game on Steam", { description: "Try searching by title on the next step." });
            return false;
        } finally { setBusy(""); }
    };

    const applyUniversalMeta = (item: UniversalMetadataItem) => {
        setMeta({
            sourceLabel: item.provider.toUpperCase(),
            title: item.title,
            description: item.description ?? "",
            developer: item.developer ?? "",
            publisher: item.publisher ?? "",
            releaseDate: item.release_date ?? "",
            genre: item.genres.join(", "),
            cover: item.cover_url ?? "",
            background: item.background_url ?? "",
            logo: item.logo_url ?? "",
            metacritic: item.metacritic_score,
            rating: item.rating,
            platforms: item.platforms.length ? item.platforms.join(", ") : null,
            steamAppId: item.steam_app_id,
        });
        if (item.title) setTitle(item.title);
        if (item.steam_app_id && !appId.trim()) setAppId(String(item.steam_app_id));
        setApplyMeta(true);
    };

    const pick = async () => {
        const sel = await openDialog({ multiple: false, filters: [{ name: "Executables", extensions: ["exe"] }] }).catch(() => null);
        if (typeof sel !== "string") return;
        setExePath(sel); setBusy("scan"); setStep("details");
        try {
            const r = await call<ScanResult>("scan_single_game", { path: sel });
            setExePath(r.executable_path); setTitle(r.guessed_title); setInstallDir(r.install_dir);
            setScan(r); setCrack(r.crack_type); setMeta(null);
            setAchPath(r.achievements_json || r.achievements_ini || r.achievements_xml || null);
            // Anadius records an EA content id, not a Steam one. Without an id, match the name on Steam.
            const steamId = (r.crack_type !== "anadius" && r.app_id) || String((await findSteamAppId(r.guessed_title)) ?? "");
            setAppId(steamId);
            if (steamId) await loadSteam(steamId, true);
        } catch (e) {
            console.error("Scanner failed:", e);
            const cleaned = await call<string>("clean_title", { filename: sel.split(/[\\/]/).pop() || "" }).catch(() => "");
            setTitle(cleaned);
        } finally { setBusy(""); }
    };

    const next = async () => {
        if (step === "details") {
            if (!title.trim()) return toast.error("Give the game a title");
            if (appId.trim() && !meta) await loadSteam(appId, true);
            setStep("metadata");
        } else if (step === "metadata") setStep("confirm");
    };
    const back = () => setStep((s) => (s === "confirm" ? "metadata" : s === "metadata" ? "details" : "pick"));

    const importGame = async () => {
        setBusy("import");
        try {
            const cache = async (url: string | null | undefined, type: string) => {
                if (!url || !url.startsWith("http")) return url ?? null;
                return call<string>("download_url_to_cache", { url, imageType: type }).catch(() => null);
            };
            const use = applyMeta && meta;
            const [cover, bg, logo] = use ? await Promise.all([cache(meta.cover, "cover"), cache(meta.background, "background"), cache(meta.logo, "logo")]) : [null, null, null];
            const finalSteamId = appId.trim() ? parseInt(appId, 10) || null : (use ? meta.steamAppId : null);
            const game: NewGame = {
                id: crypto.randomUUID(), title: title.trim(), executable_path: exePath, source: "manual",
                added_at: new Date().toISOString(), is_favorite: false, run_as_admin: false,
                cover_path: cover, background_path: bg, logo_path: logo,
                description: use ? meta.description : null, developer: use ? meta.developer : null, publisher: use ? meta.publisher : null,
                release_date: use ? meta.releaseDate : null, genre: use ? meta.genre : null,
                metacritic_score: use ? meta.metacritic : null, rating: use ? meta.rating : null, platforms: use ? meta.platforms : null,
                install_dir: installDir, steam_app_id: finalSteamId,
                crack_type: crack, app_id: finalSteamId ? String(finalSteamId) : null, manual_achievement_path: achPath,
                custom_bgm_paths: [], execution_method: method, launcher_path: launcherPath || null,
                launch_args: launchArgs.trim() || null,
            };
            await call("add_game", { game });
            await useGameStore.getState().awaitGame(game.id);
            toast.success("Game added", { description: game.title });
            close();
        } catch (e) { toast.error("Couldn't add game", { description: errMsg(e) }); setBusy(""); }
    };

    const idx = STEPS.indexOf(step);

    return (
        <Modal
            open onClose={() => busy !== "import" && close()} size="lg" icon={<Gamepad2 size={18} />}
            title="Add a game" subtitle={`Step ${idx + 1} of ${STEPS.length} · ${STEP_LABEL[step]}`}
            footer={step === "pick" ? <><span /><Button variant="secondary" onClick={close}>Cancel</Button></> : (
                <>
                    <Button variant="ghost" icon={<ChevronLeft size={15} />} onClick={back} disabled={busy !== ""}>Back</Button>
                    {step === "confirm" ? (
                        <Button variant="tactical" loading={busy === "import"} onClick={() => void importGame()}>Add to library</Button>
                    ) : (
                        <Button variant="tactical" loading={busy === "steam"} disabled={busy === "scan"} onClick={() => void next()}>
                            Continue
                        </Button>
                    )}
                </>
            )}
        >
            <ProgressBar value={((idx + 1) / STEPS.length) * 100} height={3} className="mb-6" />

            {step === "pick" && (
                <div className="flex flex-col items-center gap-5 py-10 text-center">
                    <div className="hud-brackets grid h-16 w-16 place-items-center rounded-[2px] border border-line-strong bg-white/[0.03] text-accent"><FolderOpen size={26} /></div>
                    <div className="max-w-sm">
                        <h3 className="hud-title text-lg">Pick the game's .exe</h3>
                        <p className="mt-1.5 text-sm italic leading-relaxed text-fg-mute">Detects titles, Steam App IDs, and achievement files automatically.</p>
                    </div>
                    <Button variant="tactical" size="lg" icon={<FolderOpen size={16} />} onClick={() => void pick()}>Choose executable</Button>
                </div>
            )}

            {step === "details" && (busy === "scan" ? (
                <div className="grid place-items-center gap-4 py-16 text-center">
                    <Spinner size={28} className="text-accent" />
                    <div><p className="font-medium">Analysing game files…</p><p className="mt-1 text-xs text-fg-mute">Detecting emulator, App ID and achievement files</p></div>
                </div>
            ) : (
                <div className="space-y-5">
                    <div className="truncate rounded-[2px] border border-line bg-black/25 px-3 py-2 font-mono text-xs text-fg-mute" title={exePath}>{exePath}</div>
                    <Field label="Title"><TextInput data-autofocus value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Game title" icon={<Gamepad2 size={15} />} /></Field>
                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Steam App ID (optional)" hint="Or search Steam / Xbox / IGDB / RAWG on the next step.">
                            <TextInput mono icon={<Hash size={14} />} value={appId} onChange={(e) => { setAppId(e.target.value.replace(/\D/g, "")); setMeta(null); }} placeholder="e.g. 1245620" />
                        </Field>
                        <Field label="Launch arguments"><TextInput mono value={launchArgs} onChange={(e) => setLaunchArgs(e.target.value)} placeholder="-windowed -novid" /></Field>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        <Badge tone={crack && crack !== "unknown" ? "ok" : "neutral"} icon={crack && crack !== "unknown" ? <CheckCircle2 size={11} /> : <Activity size={11} />}>Emulator: {crack ?? "unknown"}</Badge>
                        {achPath && <Badge tone="warn">Achievements file found</Badge>}
                        {/-shipping\.exe$/i.test(exePath) && <Badge tone="accent">Unreal Engine shipping exe</Badge>}
                        {scan?.store_id && <Badge>Microsoft Store ID {scan.store_id}</Badge>}
                    </div>
                    {!!scan?.emulator_files.length && (
                        <p className="font-mono text-[11px] text-fg-mute">Emulator files: {scan.emulator_files.join(", ")}</p>
                    )}
                    <div>
                        <button type="button" onClick={() => setShowAdvanced(!showAdvanced)} className="font-display text-[12px] font-semibold text-accent hover:underline">
                            {showAdvanced ? "Hide" : "Show"} launch method options
                        </button>
                        {showAdvanced && (
                            <div className="mt-3">
                                <ExecutionMethodSettings
                                    executionMethod={method}
                                    setExecutionMethod={setMethod}
                                    launcherPath={launcherPath}
                                    setLauncherPath={setLauncherPath}
                                />
                            </div>
                        )}
                    </div>
                </div>
            ))}

            {step === "metadata" && (busy === "steam" ? (
                <div className="grid place-items-center gap-4 py-16"><Spinner size={28} className="text-accent" /><p className="font-medium">Fetching metadata…</p></div>
            ) : meta ? (
                <div className="space-y-5">
                    <div className="flex items-center gap-3 rounded-[2px] border border-accent/35 bg-accent/[0.08] p-3.5">
                        <Sparkles size={17} className="shrink-0 text-accent" />
                        <div className="min-w-0 flex-1 text-[13px]">
                            <div className="font-medium">{meta.sourceLabel} metadata matched for {meta.title}</div>
                            <div className="text-fg-mute">Artwork, description, developer, genres{meta.steamAppId ? ` · Steam ID ${meta.steamAppId}` : ""}.</div>
                        </div>
                        <Button size="sm" variant="ghost" onClick={() => setMeta(null)}>Change</Button>
                        <Button size="sm" variant={applyMeta ? "tactical" : "secondary"} onClick={() => setApplyMeta(!applyMeta)}>{applyMeta ? "Applying" : "Skipped"}</Button>
                    </div>
                    <div className={cn("grid grid-cols-[130px_1fr] gap-5 transition-opacity", !applyMeta && "pointer-events-none opacity-35")}>
                        <img src={meta.cover} alt="Cover" className="aspect-[2/3] w-full rounded-[2px] border border-line object-cover" onError={(e) => (e.currentTarget.style.visibility = "hidden")} />
                        <div className="min-w-0 space-y-3">
                            <img src={meta.background} alt="Background" className="h-28 w-full rounded-[2px] border border-line object-cover" onError={(e) => (e.currentTarget.style.visibility = "hidden")} />
                            <dl className="space-y-1.5 text-[13px]">
                                <div className="flex gap-3"><dt className="w-20 shrink-0 text-fg-mute">Developer</dt><dd className="truncate">{meta.developer || "-"}</dd></div>
                                <div className="flex gap-3"><dt className="w-20 shrink-0 text-fg-mute">Genre</dt><dd className="truncate">{meta.genre || "-"}</dd></div>
                                <div className="flex gap-3"><dt className="w-20 shrink-0 text-fg-mute">Released</dt><dd>{meta.releaseDate || "-"}</dd></div>
                            </dl>
                        </div>
                    </div>
                </div>
            ) : (
                <div className="space-y-4">
                    <div className="flex items-center gap-2 text-sm text-fg-soft">
                        <Globe size={15} className="text-accent" />
                        <span>Search Steam, Xbox Store, IGDB, or RAWG to pull artwork and metadata (optional).</span>
                    </div>
                    <MetadataSearchPanel initialQuery={title} onSelect={applyUniversalMeta} />
                </div>
            ))}

            {step === "confirm" && (
                <div className="space-y-5 py-2 text-center">
                    <div className="hud-brackets relative mx-auto h-56 w-[150px] overflow-hidden rounded-[2px] border border-line-strong bg-raised shadow-pop">
                        {applyMeta && meta?.cover ? <img src={meta.cover} alt="" className="h-full w-full object-cover" /> : <div className="grid h-full place-items-center text-fg-mute"><Gamepad2 size={34} /></div>}
                    </div>
                    <div>
                        <h3 className="hud-title text-xl">{title}</h3>
                        <p className="mx-auto mt-1 max-w-md truncate font-mono text-xs text-fg-mute" title={exePath}>{exePath}</p>
                    </div>
                    <p className="text-[13px] italic text-fg-mute">Desktop and Start Menu shortcuts will be created for you.</p>
                </div>
            )}
        </Modal>
    );
}
