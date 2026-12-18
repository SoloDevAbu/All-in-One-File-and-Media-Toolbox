import type { ComponentProps } from "react"
import { Slot } from "@radix-ui/react-slot"
import { cva } from "class-variance-authority"
import { cn } from "@/lib/utils"

const buttonVariants = cva(
  "inline-flex h-11 items-center justify-center gap-2 rounded-xl px-5 text-sm font-semibold transition-colors focus-visible:ring-4 focus-visible:ring-emerald-200 disabled:pointer-events-none disabled:opacity-50 bg-primary text-primary-foreground hover:bg-primary/90 cursor-pointer [&_svg]:size-4"
)

export function Button({ asChild, className, ...props }: ComponentProps<"button"> & { asChild?: boolean }) {
  const Component = asChild ? Slot : "button"
  // Avoid initializing the Tailwind merge tables until a caller overrides styles.
  const base = buttonVariants()
  return <Component data-slot="button" className={className ? cn(base, className) : base} {...props} />
}
