import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X, Copy, Terminal } from "lucide-react";
import { isTauri } from "../../lib/tauri";
import { useDevConsoleStore } from "../../store/devConsoleStore";
import { cn } from "../../lib/utils";

const winBtn =
    "grid h-full w-11 place-items-center text-fg-soft/80 transition-[background-color,color] duration-150 focus-visible:outline-offset-[-2px]";

export function TitleBar() {
    const [maximized, setMaximized] = useState(false);
    const showDev = useDevConsoleStore((s) => s.showDevButtons);
    const toggleDev = useDevConsoleStore((s) => s.toggle);

    useEffect(() => {
        if (!isTauri()) return;
        const w = getCurrentWindow();
        let t: ReturnType<typeof setTimeout>;
        const sync = () => w.isMaximized().then(setMaximized).catch(() => { });
        sync();
        // onResized fires continuously while dragging an edge: debounce the IPC round-trip
        const un = w.onResized(() => { clearTimeout(t); t = setTimeout(sync, 120); });
        return () => { clearTimeout(t); un.then((f) => f()); };
    }, []);

    const win = () => (isTauri() ? getCurrentWindow() : null);

    return (
        <header className="pointer-events-none fixed inset-x-0 top-0 z-[200] flex h-10 select-none items-center bg-gradient-to-b from-[#070a10]/70 via-[#070a10]/25 to-transparent">
            {/* Native drag region: seamless full-width drag + OS-handled double-click maximise */}
            <div data-tauri-drag-region className="pointer-events-auto flex h-full min-w-0 flex-1 items-center gap-2.5 pl-4">
                <img
                    data-tauri-drag-region
                    src="/cl_logo.png"
                    alt=""
                    className="pointer-events-none h-[16px] w-[16px] object-contain drop-shadow-[0_1px_4px_rgba(0,0,0,0.75)]"
                />
                <span
                    data-tauri-drag-region
                    className="pointer-events-none font-display text-[12px] font-bold uppercase tracking-[0.24em] text-fg/85 drop-shadow-[0_1px_6px_rgba(0,0,0,0.8)]"
                >
                    CiraLaunch
                </span>
            </div>

            <div className="pointer-events-auto flex h-full items-stretch">
                {showDev && (
                    <button onClick={toggleDev} aria-label="Developer console" title="Developer console" className={cn(winBtn, "hover:bg-white/[0.1] hover:text-accent")}>
                        <Terminal size={14} />
                    </button>
                )}
                <button onClick={() => win()?.minimize()} aria-label="Minimize" className={cn(winBtn, "hover:bg-white/[0.1] hover:text-white")}>
                    <Minus size={14} />
                </button>
                <button onClick={() => win()?.toggleMaximize()} aria-label={maximized ? "Restore" : "Maximize"} className={cn(winBtn, "hover:bg-white/[0.1] hover:text-white")}>
                    {maximized ? <Copy size={12} className="-scale-x-100" /> : <Square size={11} />}
                </button>
                <button onClick={() => win()?.close()} aria-label="Close" className={cn(winBtn, "hover:bg-[#dc2626] hover:text-white")}>
                    <X size={15} />
                </button>
            </div>
        </header>
    );
}
