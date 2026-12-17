import { useId, type InputHTMLAttributes, type ReactNode, type TextareaHTMLAttributes } from "react";
import { cn } from "../../lib/utils";

/* ── Switch ───────────────────────────────────────────────────────────────── */
export function Switch({
    checked, onChange, disabled, label,
}: { checked: boolean; onChange: (v: boolean) => void; disabled?: boolean; label?: string }) {
    return (
        <button
            type="button"
            role="switch"
            aria-checked={checked}
            aria-label={label}
            disabled={disabled}
            onClick={() => onChange(!checked)}
            className={cn(
                "relative h-[22px] w-10 shrink-0 rounded-[2px] border transition-[background-color,border-color] duration-150 ease-[var(--ease-out)] disabled:opacity-45",
                checked ? "border-accent bg-accent" : "border-line-strong bg-white/[0.07]",
            )}
        >
            <span
                className={cn(
                    "absolute left-[2px] top-[2px] h-4 w-4 rounded-[1px] shadow transition-transform duration-150 ease-[var(--ease-out)]",
                    checked ? "translate-x-[18px] bg-accent-fg" : "translate-x-0 bg-white",
                )}
            />
        </button>
    );
}

/* ── Slider ───────────────────────────────────────────────────────────────── */
export function Slider({
    value, min = 0, max = 100, step = 1, onChange, format, label,
}: {
    value: number; min?: number; max?: number; step?: number;
    onChange: (v: number) => void; format?: (v: number) => string; label?: string;
}) {
    const pct = ((value - min) / (max - min)) * 100;
    return (
        <div className="flex items-center gap-3">
            <input
                type="range"
                aria-label={label}
                min={min}
                max={max}
                step={step}
                value={value}
                onChange={(e) => onChange(Number(e.target.value))}
                className="slider h-1.5 w-full cursor-pointer appearance-none rounded-[1px] outline-none"
                style={{ background: `linear-gradient(90deg, var(--color-accent) ${pct}%, rgb(255 255 255 / 0.12) ${pct}%)` }}
            />
            <span className="w-16 shrink-0 text-right font-mono text-xs tabular-nums text-fg-soft">
                {format ? format(value) : value}
            </span>
        </div>
    );
}

/* ── Field / inputs ───────────────────────────────────────────────────────── */
export function Field({
    label, hint, children, className,
}: { label?: ReactNode; hint?: ReactNode; children: ReactNode; className?: string }) {
    return (
        <div className={cn("space-y-1.5", className)}>
            {label && <label className="block font-display text-[12px] font-semibold uppercase tracking-[0.12em] text-fg-soft">{label}</label>}
            {children}
            {hint && <p className="text-xs leading-relaxed text-fg-mute">{hint}</p>}
        </div>
    );
}

const inputBase =
    "w-full rounded-[2px] border border-line-strong bg-raised/90 px-3 text-sm text-fg outline-none transition-[border-color,background-color] duration-150 placeholder:text-fg-mute hover:border-white/35 focus:border-white/75 focus:bg-overlay disabled:opacity-50";

export function TextInput({
    icon, mono, className, ...rest
}: InputHTMLAttributes<HTMLInputElement> & { icon?: ReactNode; mono?: boolean }) {
    return (
        <div className="relative min-w-0 flex-1">
            {icon && <span className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-fg-mute">{icon}</span>}
            <input
                spellCheck={false}
                className={cn(inputBase, "h-9", icon ? "pl-9" : "", mono && "font-mono text-[13px]", className)}
                {...rest}
            />
        </div>
    );
}

export function TextArea({ className, mono, ...rest }: TextareaHTMLAttributes<HTMLTextAreaElement> & { mono?: boolean }) {
    return (
        <textarea
            spellCheck={false}
            className={cn(inputBase, "min-h-[96px] resize-y py-2.5 leading-relaxed", mono && "font-mono text-[13px]", className)}
            {...rest}
        />
    );
}

/* ── Segmented control (Halo tactical tab bar) ────────────────────────────── */
export function Segmented<T extends string>({
    value, options, onChange, size = "md",
}: {
    value: T;
    options: { value: T; label: ReactNode; icon?: ReactNode }[];
    onChange: (v: T) => void;
    size?: "sm" | "md";
}) {
    return (
        <div role="tablist" className="inline-flex rounded-[2px] border border-line-strong bg-black/35 p-0.5">
            {options.map((o) => {
                const active = value === o.value;
                return (
                    <button
                        key={o.value}
                        role="tab"
                        aria-selected={active}
                        onClick={() => onChange(o.value)}
                        className={cn(
                            "inline-flex items-center gap-1.5 rounded-[1px] font-display font-semibold uppercase tracking-[0.11em] transition-[background-color,color] duration-150",
                            size === "sm" ? "h-7 px-3 text-[12px]" : "h-8 px-4 text-[13px]",
                            active ? "bg-select-bg text-select-fg" : "text-fg-soft hover:bg-white/[0.06] hover:text-fg",
                        )}
                    >
                        {o.icon}
                        {o.label}
                    </button>
                );
            })}
        </div>
    );
}

/* ── Badge / Kbd ──────────────────────────────────────────────────────────── */
const TONES = {
    neutral: "bg-white/[0.06] text-fg-soft border-line-strong",
    accent: "bg-accent/14 text-accent border-accent/35",
    ok: "bg-ok/12 text-ok border-ok/35",
    warn: "bg-warn/12 text-warn border-warn/35",
    danger: "bg-danger/12 text-danger border-danger/35",
} as const;

export function Badge({
    tone = "neutral", icon, children, className, title,
}: { tone?: keyof typeof TONES; icon?: ReactNode; children: ReactNode; className?: string; title?: string }) {
    return (
        <span
            title={title}
            className={cn(
                "inline-flex items-center gap-1.5 whitespace-nowrap rounded-[2px] border px-2 py-0.5 font-display text-[11px] font-semibold uppercase tracking-[0.09em]",
                TONES[tone],
                className,
            )}
        >
            {icon}
            {children}
        </span>
    );
}

export function Kbd({ children, inverted }: { children: ReactNode; inverted?: boolean }) {
    return (
        <kbd
            className={cn(
                "inline-flex h-[18px] min-w-[18px] items-center justify-center rounded-[2px] px-1 font-display text-[10px] font-bold uppercase tracking-[0.06em]",
                inverted
                    ? "bg-select-bg text-select-fg"
                    : "border border-line-strong bg-white/[0.08] text-fg-soft",
            )}
        >
            {children}
        </kbd>
    );
}

/* ── Progress ─────────────────────────────────────────────────────────────── */
export function ProgressBar({
    value, tone = "accent", indeterminate, className, height = 5,
}: { value?: number; tone?: "accent" | "ok" | "warn" | "danger"; indeterminate?: boolean; className?: string; height?: number }) {
    const fill = { accent: "bg-accent", ok: "bg-ok", warn: "bg-warn", danger: "bg-danger" }[tone];
    return (
        <div
            className={cn("relative w-full overflow-hidden rounded-[1px] bg-white/[0.09]", className)}
            style={{ height }}
            role="progressbar"
            aria-valuenow={indeterminate ? undefined : Math.round(value ?? 0)}
            aria-valuemin={0}
            aria-valuemax={100}
        >
            {indeterminate ? (
                <div className={cn("absolute inset-y-0 w-1/3 rounded-[1px]", fill)} style={{ animation: "indeterminate 1.3s ease-in-out infinite" }} />
            ) : (
                // transform instead of width: stays on the compositor, no layout per tick
                <div
                    className={cn("h-full w-full origin-left rounded-[1px] transition-transform duration-300 ease-[var(--ease-out)]", fill)}
                    style={{ transform: `scaleX(${Math.max(0, Math.min(100, value ?? 0)) / 100})` }}
                />
            )}
        </div>
    );
}

/* ── Settings layout helpers ──────────────────────────────────────────────── */
export function SettingRow({
    title, description, children, stacked,
}: { title: ReactNode; description?: ReactNode; children?: ReactNode; stacked?: boolean }) {
    const id = useId();
    return (
        <div className={cn("flex gap-4 py-3.5", stacked ? "flex-col" : "items-center justify-between")}>
            <div className="min-w-0">
                <div id={id} className="text-sm font-medium text-fg">{title}</div>
                {description && <p className="mt-0.5 max-w-xl text-[13px] leading-relaxed text-fg-mute">{description}</p>}
            </div>
            {children && <div className={cn(stacked ? "w-full" : "shrink-0")}>{children}</div>}
        </div>
    );
}

export function Card({ title, description, children, className, action }: {
    title?: ReactNode; description?: ReactNode; children: ReactNode; className?: string; action?: ReactNode;
}) {
    return (
        <section className={cn("surface", className)}>
            {(title || action) && (
                <header className="flex items-start justify-between gap-4 border-b border-line px-5 py-3.5">
                    <div>
                        <h3 className="hud-title text-[14px] tracking-[0.12em]">{title}</h3>
                        {description && <p className="mt-0.5 text-[13px] text-fg-mute">{description}</p>}
                    </div>
                    {action}
                </header>
            )}
            <div className="divide-y divide-line px-5">{children}</div>
        </section>
    );
}

/* ── Empty state ──────────────────────────────────────────────────────────── */
export function EmptyState({
    icon, title, description, actions, className,
}: { icon: ReactNode; title: string; description?: ReactNode; actions?: ReactNode; className?: string }) {
    return (
        <div className={cn("flex flex-col items-center justify-center px-6 py-16 text-center", className)}>
            <div className="hud-brackets mb-5 grid h-16 w-16 place-items-center rounded-[2px] border border-line-strong bg-white/[0.03] text-fg-soft">{icon}</div>
            <h3 className="hud-title text-xl tracking-[0.1em]">{title}</h3>
            {description && <p className="mt-2 max-w-md text-sm italic leading-relaxed text-fg-mute">{description}</p>}
            {actions && <div className="mt-6 flex flex-wrap items-center justify-center gap-3">{actions}</div>}
        </div>
    );
}

/* ── Tooltip (CSS only, zero JS) ──────────────────────────────────────────── */
export function Tooltip({
    label, children, side = "right",
}: { label: ReactNode; children: ReactNode; side?: "right" | "top" | "bottom" }) {
    const pos = {
        right: "left-[calc(100%+10px)] top-1/2 -translate-y-1/2",
        top: "bottom-[calc(100%+10px)] left-1/2 -translate-x-1/2",
        bottom: "top-[calc(100%+10px)] left-1/2 -translate-x-1/2",
    }[side];
    return (
        <div className="group/tt relative">
            {children}
            <div
                role="tooltip"
                className={cn(
                    "pointer-events-none absolute z-[300] whitespace-nowrap rounded-[2px] border border-line-strong bg-[#0a0f18]/95 px-2.5 py-1 font-display text-[11px] font-semibold uppercase tracking-[0.1em] text-fg opacity-0 shadow-pop transition-opacity delay-200 duration-150 group-hover/tt:opacity-100",
                    pos,
                )}
            >
                {label}
            </div>
        </div>
    );
}
