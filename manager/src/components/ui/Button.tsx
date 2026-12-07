import type { ButtonHTMLAttributes, ReactNode } from "react";

const variants = {
  primary: "border-accent bg-accent text-primary hover:bg-accent-hover",
  secondary: "border-line bg-panel text-primary hover:bg-raised",
  danger: "border-error bg-transparent text-error hover:bg-raised",
  ghost: "border-transparent bg-transparent text-secondary hover:bg-raised hover:text-primary",
} as const;

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: keyof typeof variants;
  children: ReactNode;
}

export function Button({
  variant = "secondary",
  className = "",
  children,
  type = "button",
  ...props
}: ButtonProps) {
  return (
    <button
      type={type}
      className={`inline-flex h-9 items-center justify-center gap-2 rounded-md border px-3 text-sm font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${variants[variant]} ${className}`}
      {...props}
    >
      {children}
    </button>
  );
}
