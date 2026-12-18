import clsx from "clsx";
import { Camera, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button } from "../../components/ui";
import { initials } from "../../lib/profile";
import { useApp } from "../../stores/app";
import type { UserProfile } from "../../types";

export const EMPTY_PROFILE: UserProfile = { name: "", role: "", team: "", email: "", avatar: null, asked: false };


/** Marks the profile question as answered without changing anything. */
export async function skipProfile() {
  const { profile, saveProfile } = useApp.getState();
  return saveProfile({ ...(profile ?? EMPTY_PROFILE), asked: true });
}

/** Your picture, or your initials, or a plain circle. */
export function Avatar({ profile, size = 28, className }: { profile: Pick<UserProfile, "name" | "avatar"> | null; size?: number; className?: string }) {
  const style = { width: size, height: size, fontSize: Math.round(size * 0.4) };
  if (profile?.avatar) {
    return <img src={profile.avatar} alt="" style={style} className={clsx("shrink-0 rounded-full object-cover", className)} />;
  }
  return (
    <span style={style} className={clsx("inline-flex shrink-0 items-center justify-center rounded-full bg-accent/15 font-semibold text-accent", className)} aria-hidden>
      {initials(profile?.name ?? "")}
    </span>
  );
}

/** Crops the centre square and resizes to 256 px JPEG, so the stored picture stays small. */
export async function resizePicture(file: File, px = 256): Promise<string> {
  if (!/^image\/(png|jpeg|webp|heic|heif|gif)$/.test(file.type)) throw new Error("Choose a PNG, JPEG or WebP picture");
  const bitmap = await createImageBitmap(file);
  const side = Math.min(bitmap.width, bitmap.height);
  const canvas = document.createElement("canvas");
  canvas.width = px;
  canvas.height = px;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("This picture couldn't be read");
  ctx.drawImage(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, px, px);
  bitmap.close();
  return canvas.toDataURL("image/jpeg", 0.85);
}

const FIELD = "mt-1 h-9 w-full rounded-lg border border-line bg-canvas px-2.5 text-[13.5px] outline-none focus:border-accent";

/**
 * Name, role, team, email and picture. Used in onboarding, Settings and the
 * sidebar card. `onSaved` runs after a successful save.
 */
export function ProfileForm({
  onSaved,
  submitLabel = "Save",
  extraActions,
  autoFocus,
  compact,
}: {
  onSaved?: () => void;
  submitLabel?: string;
  extraActions?: React.ReactNode;
  autoFocus?: boolean;
  /** Fields only, without the explanations (the profile menu; Settings shows them). */
  compact?: boolean;
}) {
  const { profile, saveProfile, toast } = useApp();
  const [draft, setDraft] = useState<UserProfile>(profile ?? EMPTY_PROFILE);
  const [saving, setSaving] = useState(false);
  const file = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (profile) setDraft(profile);
  }, [profile]);

  const set = (k: keyof UserProfile) => (e: React.ChangeEvent<HTMLInputElement>) => setDraft({ ...draft, [k]: e.target.value });
  const pick = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    e.target.value = "";
    if (!f) return;
    try {
      setDraft({ ...draft, avatar: await resizePicture(f) });
    } catch (err) {
      toast(err instanceof Error ? err.message : "This picture couldn't be read");
    }
  };
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    const ok = await saveProfile({ ...draft, asked: true });
    setSaving(false);
    if (ok) onSaved?.();
  };

  return (
    <form onSubmit={submit} className="space-y-3 text-[13px]">
      <div className="flex items-center gap-4">
        <button
          type="button"
          onClick={() => file.current?.click()}
          className="group relative rounded-full"
          aria-label={draft.avatar ? "Change picture" : "Add a picture"}
          title={draft.avatar ? "Change picture" : "Add a picture"}
        >
          <Avatar profile={draft} size={compact ? 48 : 64} />
          {!draft.avatar && !draft.name && <Camera size={20} className="absolute inset-0 m-auto text-accent" />}
          <span className="absolute inset-0 hidden items-center justify-center rounded-full bg-black/40 text-white group-hover:flex">
            <Camera size={18} />
          </span>
        </button>
        <input ref={file} type="file" accept="image/png,image/jpeg,image/webp,image/heic" className="hidden" onChange={pick} />
        <div className="text-ink-3">
          <div>{compact ? "Add a picture" : "A picture is optional."}</div>
          {draft.avatar && (
            <button type="button" className="mt-1 inline-flex items-center gap-1 text-ink-2 hover:text-rec" onClick={() => setDraft({ ...draft, avatar: null })}>
              <Trash2 size={12} /> Remove picture
            </button>
          )}
        </div>
      </div>
      <label className="block">
        <span className="text-ink-2">Your name</span>
        <input value={draft.name} onChange={set("name")} autoFocus={autoFocus} maxLength={60} placeholder="e.g. Priya Raman" className={FIELD} />
        {!compact && <span className="mt-1 block text-[12px] text-ink-3">Shown instead of “You” on your own lines, and used for your action items.</span>}
      </label>
      <div className="flex gap-3">
        <label className="block flex-1">
          <span className="text-ink-2">Role</span>
          <input value={draft.role} onChange={set("role")} maxLength={80} placeholder="e.g. Product manager" className={FIELD} />
        </label>
        <label className="block flex-1">
          <span className="text-ink-2">Team</span>
          <input value={draft.team} onChange={set("team")} maxLength={80} placeholder="e.g. Payments" className={FIELD} />
        </label>
      </div>
      <label className="block">
        <span className="text-ink-2">Email</span>
        <input type="email" value={draft.email} onChange={set("email")} maxLength={120} placeholder="you@example.com" className={FIELD} />
      </label>
      {compact ? (
        <p className="text-[12px] text-ink-3">Kept on this computer, encrypted.</p>
      ) : (
        <p className="text-[12px] leading-relaxed text-ink-3">
          Kept only on this computer, encrypted with your meetings. Your name labels your own lines, so it goes with a transcript you export or send to a
          cloud provider you approve. Role and team only help Wisp AI on this computer; your email appears only in exports you make.
        </p>
      )}
      <div className="flex items-center justify-end gap-2 pt-1">
        {extraActions}
        <Button type="submit" variant="primary" disabled={saving}>
          {submitLabel}
        </Button>
      </div>
    </form>
  );
}
