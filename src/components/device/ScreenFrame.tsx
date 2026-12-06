import { useState } from "react";
import { cn } from "@/lib/utils";

/** 单块屏幕的基准宽高比（16:9），用于按整幅画面比例推算屏幕数量 */
const SCREEN_ASPECT = 16 / 9;

interface Props {
  src: string;
  alt: string;
  className?: string;
}

/**
 * 从 Veyon 输出的整幅虚拟桌面画面中裁出主屏。
 * Veyon WebAPI 会把主屏、副屏拼成一张超宽图，直接显示会把两块屏压进一个缩略图。
 */
export function ScreenFrame({ src, alt, className }: Props) {
  const [natural, setNatural] = useState<{ width: number; height: number } | null>(null);

  // 16:9 双屏整幅约 32:9、三屏约 48:9，据此四舍五入推算屏幕数量
  const screenCount = natural
    ? Math.min(4, Math.max(1, Math.round(natural.width / natural.height / SCREEN_ASPECT)))
    : 1;
  const cropped = screenCount > 1;

  return (
    <div className={cn("relative overflow-hidden bg-black", className)}>
      <img
        src={src}
        alt={alt}
        draggable={false}
        onLoad={(e) => {
          const { naturalWidth: width, naturalHeight: height } = e.currentTarget;
          setNatural((prev) =>
            prev && prev.width === width && prev.height === height ? prev : { width, height },
          );
        }}
        className={cropped ? "absolute left-0 top-0 h-full max-w-none" : "h-full w-full object-contain"}
        style={cropped ? { width: `${screenCount * 100}%`, objectFit: "cover" } : undefined}
      />
    </div>
  );
}
