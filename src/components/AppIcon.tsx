import clsx from "clsx";
import { BrandLogo, type Brand } from "./BrandLogo";

/** Call apps with a logo to show when the app itself isn't on this computer. */
const LOGO: Record<string, Brand> = {
  zoom: "zoom",
  discord: "discord",
  whatsapp: "whatsapp",
  webex: "webex",
  firefox: "firefox",
  arc: "arc",
  brave: "brave",
  opera: "opera",
  vivaldi: "vivaldi",
};

/** True when there is an icon or a logo to show for this app (not only a letter). */
export const hasAppIcon = (appKey: string, src?: string) => !!src || appKey in LOGO;

/**
 * A call app's icon: the app's own icon when it's installed, else its logo,
 * else its first letter.
 */
export function AppIcon({ appKey, name, src, size = 28, dim }: { appKey: string; name: string; src?: string; size?: number; dim?: boolean }) {
  if (src) return <img src={src} alt="" aria-hidden width={size} height={size} className={clsx("shrink-0", dim && "opacity-40 grayscale")} />;
  const logo = LOGO[appKey];
  return (
    <span
      aria-hidden
      style={{ width: size, height: size }}
      className={clsx(
        "inline-flex shrink-0 items-center justify-center rounded-lg text-[12px] font-semibold",
        logo ? "border border-line bg-white" : "bg-sunken text-ink-2",
        dim && "opacity-40 grayscale",
      )}
    >
      {logo ? <BrandLogo brand={logo} size={Math.round(size * 0.6)} /> : name.slice(0, 1)}
    </span>
  );
}
