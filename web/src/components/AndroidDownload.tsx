"use client";

import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { Download, Smartphone, X } from "lucide-react";
import { useWalletFile } from "@/lib/useWalletFile";

/** An Android download link that first explains how to install an app from
 * outside the Play Store, with the download button in the window. */
export function AndroidDownload({
  className,
  children,
}: {
  className?: string;
  children: React.ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const file = useWalletFile();
  return (
    <>
      <a
        href={file("Orien-Wallet.apk").href}
        data-explains
        className={className}
        onClick={(event) => {
          event.preventDefault();
          setOpen(true);
        }}
      >
        {children}
      </a>
      {open && <AndroidInstall onClose={() => setOpen(false)} />}
    </>
  );
}

/** The window itself, over the whole page. */
export function AndroidInstall({ onClose }: { onClose: () => void }) {
  const apk = useWalletFile()("Orien-Wallet.apk");
  useEffect(() => {
    const close = (event: KeyboardEvent) => event.key === "Escape" && onClose();
    document.addEventListener("keydown", close);
    return () => document.removeEventListener("keydown", close);
  }, [onClose]);
  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="android-install-title"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm"
      onMouseDown={(event) => event.target === event.currentTarget && onClose()}
    >
      <div className="relative w-full max-w-[520px] space-y-5 rounded-2xl border border-line bg-surface p-6 shadow-2xl shadow-black/50 sm:p-8">
        <button
          type="button"
          aria-label="Close"
          onClick={onClose}
          className="absolute right-3 top-3 flex h-8 w-8 items-center justify-center rounded-lg text-muted transition hover:bg-raised hover:text-ink"
        >
          <X className="h-4 w-4" aria-hidden />
        </button>
        <div className="flex items-center gap-3 pr-8">
          <Smartphone className="h-6 w-6 shrink-0 text-pearl" strokeWidth={1.75} aria-hidden />
          <h2 id="android-install-title" className="text-xl font-bold tracking-tight text-ink">
            Installing Orien Wallet on Android
          </h2>
        </div>
        <p className="leading-relaxed text-muted">
          Orien Wallet for Android comes straight from us as an APK file, not from the Play Store, so Android asks
          you to allow it once. Here&apos;s what to tap:
        </p>
        <ol className="list-decimal space-y-2 pl-5 leading-relaxed text-muted marker:font-semibold marker:text-ink">
          <li>
            Tap <strong className="text-ink">Download</strong> below. If your browser asks whether to keep the file,
            tap <strong className="text-ink">Download anyway</strong>.
          </li>
          <li>
            Open <strong className="text-ink">{apk.download}</strong> from the notification or your Downloads.
          </li>
          <li>
            If Android says your browser can&apos;t install apps, tap <strong className="text-ink">Settings</strong>,
            turn on <strong className="text-ink">Allow from this source</strong>, and go back.
          </li>
          <li>
            Tap <strong className="text-ink">Install</strong>. If Play Protect offers to scan the app, say yes: it
            checks Orien Wallet and lets it install. If it asks about the app instead, tap{" "}
            <strong className="text-ink">More details</strong>, then <strong className="text-ink">Install anyway</strong>.
          </li>
        </ol>
        <p className="text-sm leading-relaxed text-muted">
          After that, Orien Wallet opens like any other app. A newer version installs right over it, and your wallets
          stay.
        </p>
        <a
          href={apk.href}
          download={apk.download}
          onClick={onClose}
          className="pearl-fill flex h-11 w-full items-center justify-center gap-2 rounded-xl px-5 text-sm font-bold transition hover:brightness-105"
        >
          <Download className="h-4 w-4" aria-hidden /> Download for Android
        </a>
      </div>
    </div>,
    document.body,
  );
}
