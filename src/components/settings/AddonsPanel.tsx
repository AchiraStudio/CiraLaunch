import { useCallback, useEffect, useState } from "react";
import { open as pick } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { FolderOpen, Plus, RefreshCw } from "lucide-react";
import { call, errMsg } from "../../lib/tauri";
import { Button } from "../ui/Button";
import { Badge, Card, SettingRow, Switch } from "../ui/controls";

interface Addon { file: string; name: string; version: string; description: string; enabled: boolean; error: string | null }
interface AddonList { folder: string; addons: Addon[] }

/** Lists the Lua add-on scripts and lets them be added or switched off. */
export function AddonsPanel() {
    const [data, setData] = useState<AddonList | null>(null);

    const load = useCallback(() => {
        call<AddonList>("list_addons").then(setData).catch((e) => toast.error("Couldn't list add-ons", { description: errMsg(e) }));
    }, []);
    useEffect(load, [load]);

    const run = async (action: () => Promise<unknown>, failure: string) => {
        try { await action(); } catch (e) { toast.error(failure, { description: errMsg(e) }); }
        load();
    };

    const add = () => run(async () => {
        const path = await pick({ multiple: false, filters: [{ name: "Lua script", extensions: ["lua"] }] });
        if (typeof path === "string") await call("import_addon", { path });
    }, "Couldn't add the script");

    return (
        <Card title="Add-on scripts" description="Lua scripts that read achievements from games CiraLaunch doesn't support on its own. Scripts can read files and save icons to their own folder, but can't change anything else, run programs or use the network.">
            {data?.addons.map((a) => (
                <SettingRow key={a.file} title={a.name} description={a.error ?? a.description}>
                    <div className="flex items-center gap-3">
                        {a.error ? <Badge tone="warn">Error</Badge> : a.version && <Badge>v{a.version}</Badge>}
                        <Switch checked={a.enabled} label={`Use ${a.name}`}
                            onChange={(enabled) => void run(() => call("set_addon_enabled", { file: a.file, enabled }), "Couldn't change the add-on")} />
                    </div>
                </SettingRow>
            ))}
            {data && data.addons.length === 0 && <p className="py-4 text-[13px] text-fg-mute">No scripts installed.</p>}
            <div className="flex flex-wrap gap-2 py-4">
                <Button size="sm" variant="secondary" icon={<Plus size={14} />} onClick={() => void add()}>Add script</Button>
                <Button size="sm" variant="ghost" icon={<FolderOpen size={14} />} disabled={!data}
                    onClick={() => data && void run(() => call("open_path_in_explorer", { path: data.folder }), "Couldn't open the folder")}>Open folder</Button>
                <Button size="sm" variant="ghost" icon={<RefreshCw size={14} />} onClick={load}>Reload</Button>
            </div>
        </Card>
    );
}
