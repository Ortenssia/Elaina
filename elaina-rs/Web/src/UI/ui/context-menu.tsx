import * as ContextMenuPrimitive from "@radix-ui/react-context-menu";
import { Fragment, type ReactNode } from "react";
import { cn } from "./cn";

export interface ContextMenuAction {
  /** Exposed as `data-action` on the item. */
  id: string;
  label: ReactNode;
  onSelect: () => void;
  disabled?: boolean;
  danger?: boolean;
  /** Draws a separator before this action. */
  separated?: boolean;
}

const itemClass = "flex w-full cursor-pointer select-none items-center gap-2 rounded-control px-3 py-1.5 text-left text-xs text-ink-muted outline-none transition duration-150 ease-standard data-[highlighted]:bg-white/10 data-[highlighted]:text-ink data-[disabled]:cursor-not-allowed data-[disabled]:opacity-40";

/**
 * A menu for its single child, opened by right click, the context-menu key or
 * Shift+F10. The child must not cancel its own contextmenu event.
 */
export function ContextMenu({ label, actions, disabled, children }: { label: string; actions: ContextMenuAction[]; disabled?: boolean; children: ReactNode }) {
  return (
    <ContextMenuPrimitive.Root>
      <ContextMenuPrimitive.Trigger asChild disabled={disabled}>{children}</ContextMenuPrimitive.Trigger>
      <ContextMenuPrimitive.Portal>
        <ContextMenuPrimitive.Content
          aria-label={label}
          collisionPadding={8}
          className="z-50 min-w-40 rounded-panel border border-line-strong/60 bg-surface/95 p-1.5 shadow-popover backdrop-blur-2xl"
        >
          {actions.map((action) => (
            <Fragment key={action.id}>
              {action.separated && <ContextMenuPrimitive.Separator className="my-1 h-px bg-line" />}
              <ContextMenuPrimitive.Item
                data-action={action.id}
                disabled={action.disabled}
                onSelect={action.onSelect}
                className={cn(itemClass, action.danger && "text-rose-300 data-[highlighted]:bg-danger/20 data-[highlighted]:text-rose-200")}
              >
                {action.label}
              </ContextMenuPrimitive.Item>
            </Fragment>
          ))}
        </ContextMenuPrimitive.Content>
      </ContextMenuPrimitive.Portal>
    </ContextMenuPrimitive.Root>
  );
}
