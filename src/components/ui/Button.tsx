import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from "react";
import { cn } from "../../lib/utils";
import { Spinner } from "./Spinner";

type Variant = "primary" | "tactical" | "secondary" | "ghost" | "danger" | "success";
type Size = "sm" | "md" | "lg";

const VARIANTS: Record<Variant, string> = {
    primary: "bg-accent text-accent-fg border border-accent hover:brightness-110 active:brightness-95 shadow-[0_6px_22px_-10px_var(--color-accent)]",
    tactical: "bg-select-bg text-select-fg border border-white hover:bg-white shadow-[0_8px_24px_-10px_rgba(255,255,255,0.35)]",
    secondary: "bg-white/[0.04] text-fg border border-line-strong hover:bg-white/[0.1] hover:border-white/45",
    ghost: "text-fg-soft border border-transparent hover:text-fg hover:bg-white/[0.07]",
    danger: "bg-danger/14 text-danger border border-danger/35 hover:bg-danger/25 hover:border-danger/60",
    success: "bg-ok/14 text-ok border border-ok/35 hover:bg-ok/25 hover:border-ok/60",
};

const SIZES: Record<Size, string> = {
    sm: "h-8 px-3 text-[12px] gap-1.5 rounded-[2px]",
    md: "h-9 px-4 text-[13px] gap-2 rounded-[2px]",
    lg: "h-11 px-6 text-[14px] gap-2.5 rounded-[2px]",
};

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
    variant?: Variant;
    size?: Size;
    loading?: boolean;
    icon?: ReactNode;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
    { variant = "secondary", size = "md", loading, icon, className, children, disabled, type = "button", ...rest },
    ref,
) {
    return (
        <button
            ref={ref}
            type={type}
            disabled={disabled || loading}
            className={cn(
                "inline-flex shrink-0 select-none items-center justify-center whitespace-nowrap font-display font-semibold uppercase tracking-[0.11em]",
                "transition-[background-color,border-color,color,filter,transform] duration-150 ease-[var(--ease-out)] active:scale-[0.97] disabled:pointer-events-none disabled:opacity-45",
                VARIANTS[variant],
                SIZES[size],
                className,
            )}
            {...rest}
        >
            {loading ? <Spinner size={size === "lg" ? 17 : 14} /> : icon}
            {children}
        </button>
    );
});

interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
    label: string;
    size?: "sm" | "md" | "lg";
    active?: boolean;
    tone?: "default" | "danger" | "accent";
}

const ICON_SIZES = { sm: "h-7 w-7", md: "h-9 w-9", lg: "h-11 w-11" } as const;

/** Square icon-only button. `label` doubles as the tooltip and the accessible name. */
export const IconButton = forwardRef<HTMLButtonElement, IconButtonProps>(function IconButton(
    { label, size = "md", active, tone = "default", className, children, type = "button", ...rest },
    ref,
) {
    return (
        <button
            ref={ref}
            type={type}
            aria-label={label}
            title={label}
            className={cn(
                "inline-flex shrink-0 items-center justify-center rounded-[2px] transition-[background-color,border-color,color,transform] duration-150 ease-[var(--ease-out)] active:scale-[0.95] disabled:pointer-events-none disabled:opacity-45",
                ICON_SIZES[size],
                tone === "danger"
                    ? "text-fg-soft hover:bg-danger/18 hover:text-danger"
                    : tone === "accent" || active
                        ? "bg-accent/18 text-accent hover:bg-accent/28"
                        : "text-fg-soft hover:bg-white/[0.09] hover:text-fg",
                className,
            )}
            {...rest}
        >
            {children}
        </button>
    );
});
