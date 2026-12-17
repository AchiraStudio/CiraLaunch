import { cn } from "../../lib/utils";

/** Three bouncing bars that mark whatever is playing. Animates transform only. */
export function Equalizer({ active = true, className }: { active?: boolean; className?: string }) {
    return (
        <span className={cn("eq", !active && "eq-paused", className)} aria-hidden="true">
            <i /><i /><i />
        </span>
    );
}
