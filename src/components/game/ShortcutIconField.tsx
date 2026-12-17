import { useEffect, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { AppWindow, FolderOpen, RotateCcw } from "lucide-react";
import { call, errMsg } from "../../lib/tauri";
import { Button } from "../ui/Button";

const IMAGE_TYPES = [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "bmp", "gif", "ico"] }];

/** The icon on this game's desktop and Start Menu shortcuts. Changes apply right away. */
export function ShortcutIconField({ gameId }: { gameId: string }) {
    const [icon, setIcon] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    useEffect(() => {
        call<string | null>("get_game_icon", { gameId }).then(setIcon).catch(() => setIcon(null));
    }, [gameId]);

    const apply = async (sourcePath: string | null) => {
        setBusy(true);
        try {
            setIcon(await call<string | null>("set_game_icon", { gameId, sourcePath }));
            toast.success(sourcePath ? "Shortcut icon updated" : "Using the game's own icon");
        } catch (e) {
            toast.error("Couldn't change the icon", { description: errMsg(e) });
        } finally {
            setBusy(false);
        }
    };

    const choose = async () => {
        const path = await openDialog({ multiple: false, filters: IMAGE_TYPES }).catch(() => null);
        if (typeof path === "string") await apply(path);
    };

    return (
        <div className="flex gap-4">
            <div className="grid h-16 w-16 shrink-0 place-items-center overflow-hidden rounded-[2px] border border-line bg-black/30 text-fg-mute">
                {icon ? <img key={icon} src={icon} alt="Shortcut icon" className="h-12 w-12 animate-pop-in object-contain" /> : <AppWindow size={20} />}
            </div>
            <div className="min-w-0 flex-1 space-y-2">
                <span className="font-display text-[12px] font-semibold text-fg-soft">Shortcut icon</span>
                <div className="flex flex-wrap gap-2">
                    <Button size="sm" variant="secondary" loading={busy} icon={<FolderOpen size={14} />} onClick={() => void choose()}>Choose image</Button>
                    <Button size="sm" variant="ghost" disabled={busy} icon={<RotateCcw size={13} />} onClick={() => void apply(null)}>Use the game's icon</Button>
                </div>
                <p className="text-xs text-fg-mute">Any image works (PNG, JPG, WebP, BMP, GIF, ICO). It is converted to .ico for you.</p>
            </div>
        </div>
    );
}
