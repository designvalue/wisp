import { Eye, EyeOff, KeyRound, LockKeyhole, Megaphone, PhoneOff, ShieldCheck, WifiOff } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, PageHero, Section } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { EncryptionStatus } from "../../types";
import { SignInSetting } from "../signin/SignInSetting";
import { VoiceSettings } from "./VoiceSettings";

const PROMISES: { icon: React.ReactNode; title: string; text: string }[] = [
  {
    icon: <LockKeyhole size={16} />,
    title: "Kept here, encrypted",
    text: "Recordings, transcripts and notes are made and kept on this computer.",
  },
  {
    icon: <WifiOff size={16} />,
    title: "No account, no tracking",
    text: "Wisp goes online only for downloads you start, online models you turn on, and update checks.",
  },
  {
    icon: <PhoneOff size={16} />,
    title: "Never joins your calls",
    text: "It only notices when a call app starts using the microphone.",
  },
  {
    icon: <Megaphone size={16} />,
    title: "Tell people you record",
    text: "Follow local law and your organization’s rules when you record others.",
  },
];

/** Settings → Privacy: what Wisp promises, the lock, encryption and the recovery key, and voices. */
export function PrivacyPage() {
  const [encryption, setEncryption] = useState<EncryptionStatus | null>(null);
  useEffect(() => {
    ipc.encryptionStatus().then(setEncryption).catch(() => setEncryption(null));
  }, []);
  const done = !!encryption && encryption.database && encryption.recordingsPlain === 0;

  return (
    <>
      <PageHero
        icon={<ShieldCheck size={26} />}
        tone={done ? "ok" : "accent"}
        title="Your meetings stay on this computer"
        footer={
          <ul className="grid grid-cols-2 gap-x-6 gap-y-4">
            {PROMISES.map((p) => (
              <li key={p.title} className="flex gap-3">
                <span className="mt-0.5 inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-sunken text-ink-2">{p.icon}</span>
                <span className="min-w-0">
                  <span className="block text-[13.5px]">{p.title}</span>
                  <span className="block text-[12.5px] leading-snug text-ink-3">{p.text}</span>
                </span>
              </li>
            ))}
          </ul>
        }
      >
        {encryption
          ? done
            ? "Everything is encrypted on this device."
            : `Encrypting your data… ${encryption.recordingsPlain} earlier recording${encryption.recordingsPlain === 1 ? " is" : "s are"} still to do.`
          : "Wisp keeps everything on this computer, encrypted."}
      </PageHero>

      <Section title="Lock Wisp">
        <SignInSetting />
      </Section>

      {encryption && <Encryption status={encryption} />}

      <VoiceSettings />
    </>
  );
}

function Encryption({ status }: { status: EncryptionStatus }) {
  const where = status.keyStore === "keychain" ? "your system keychain" : "a private file in Wisp’s data folder (this computer has no keychain)";
  return (
    <Section
      title="Encryption"
      description={`Meetings, transcripts, notes, summaries, memory and search are kept in an encrypted database${
        status.recordingsSealed + status.recordingsPlain > 0 ? ", and recordings are encrypted files" : ""
      }. The key is kept in ${where}. Exports are ordinary files: keep them somewhere safe.`}
    >
      <RecoveryKey />
    </Section>
  );
}

/**
 * The recovery key unlocks Wisp if the keychain is ever lost or reset.
 * Shown only on request, with a warning.
 */
function RecoveryKey() {
  const toast = useApp((s) => s.toast);
  const [key, setKey] = useState<string | null>(null);
  return (
    <div className="flex items-start gap-4 py-3.5 text-[14px]">
      <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-sunken text-ink-2">
        <KeyRound size={17} />
      </span>
      <div className="min-w-0 flex-1">
        <div>Recovery key</div>
        <p className="mt-0.5 text-[12.5px] leading-snug text-ink-3">
          {key
            ? "Write it down or save it in a password manager."
            : "If this computer’s keychain is ever reset, only this key opens your meetings. Keep it away from this computer: anyone with it and your files can read them."}
        </p>
        {key && (
          <>
            <code className="mt-2 block select-all break-all rounded-lg bg-canvas px-3 py-2 font-mono text-[12.5px] text-ink">{key}</code>
            <Button size="sm" className="mt-2" onClick={() => navigator.clipboard.writeText(key).then(() => toast("Recovery key copied", "info"))}>
              Copy
            </Button>
          </>
        )}
      </div>
      {key ? (
        <Button size="sm" variant="ghost" onClick={() => setKey(null)}>
          <EyeOff size={13} /> Hide
        </Button>
      ) : (
        <Button size="sm" onClick={() => ipc.recoveryKey().then(setKey).catch((e) => toast(errorMessage(e)))}>
          <Eye size={13} /> Show
        </Button>
      )}
    </div>
  );
}
