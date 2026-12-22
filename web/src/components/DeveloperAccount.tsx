"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { LayoutGrid, LogIn, LogOut, Settings, type LucideIcon } from "lucide-react";
import { ask } from "@/lib/market";
import { SIGNED_IN_OR_OUT, useMe } from "@/lib/useMe";
import { rememberMember } from "@/lib/member";
import { Avatar, avatarSrc } from "./market/Avatar";
import { openSignIn } from "./market/SignInDialog";

/** The pages with signing in and out in their top bar. */
export const onAccountPages = (pathname: string) => pathname.startsWith("/developers") || pathname.startsWith("/account");

/** Signing in and out, in the top bar of the pages that need an account:
 * the developer pages, where apps are sent in and followed, and the account's own. */
export function DeveloperAccount() {
  const pathname = usePathname();
  return onAccountPages(pathname) ? <Corner key={pathname} /> : null;
}

const row = "flex w-full items-center gap-3 rounded-lg px-3 py-2.5 text-left text-sm font-semibold text-ink transition hover:bg-raised disabled:opacity-60";

function Line({ icon: Icon, children }: { icon: LucideIcon; children: string }) {
  return (
    <>
      <Icon className="h-4 w-4 text-pearl" strokeWidth={2} aria-hidden />
      <span>{children}</span>
    </>
  );
}

function Corner() {
  const { account } = useMe();
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (event: MouseEvent | KeyboardEvent) => {
      if (event instanceof KeyboardEvent ? event.key === "Escape" : !box.current?.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", close);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", close);
    };
  }, [open]);

  // What the next page's bar starts from.
  useEffect(() => {
    if (account !== undefined) rememberMember(account && avatarSrc(account.name, account.picture));
  }, [account]);

  const signOut = async () => {
    setBusy(true);
    setFailed(false);
    try {
      await ask("/signout", "POST");
      setOpen(false);
      window.dispatchEvent(new Event(SIGNED_IN_OR_OUT));
    } catch {
      // Still signed in: say so, rather than look signed out on a shared computer.
      setFailed(true);
    }
    setBusy(false);
  };

  if (!account) {
    const button = (
      <button
        type="button"
        onClick={openSignIn}
        className="flex h-9 items-center gap-2 whitespace-nowrap rounded-[10px] border border-line px-3 text-sm font-semibold text-ink transition hover:bg-raised sm:h-10"
      >
        <LogIn className="h-4 w-4" strokeWidth={2.25} aria-hidden />
        <span>Sign in</span>
      </button>
    );
    if (account === null) return button;
    // Until it's known, it is drawn as this browser last was.
    return (
      <>
        <div className="if-guest">{button}</div>
        <div className="if-member" aria-hidden>
          <span className="flex h-9 w-9 items-center justify-center sm:h-10 sm:w-10">
            <span className="member-picture h-[34px] w-[34px] rounded-full border border-line bg-raised" />
          </span>
        </div>
      </>
    );
  }

  return (
    <div ref={box} className="relative">
      <button
        type="button"
        aria-label={`${account.name}: your account`}
        aria-expanded={open}
        aria-haspopup="menu"
        onClick={() => setOpen(!open)}
        className={`flex h-9 w-9 items-center justify-center rounded-full transition sm:h-10 sm:w-10 ${
          open ? "ring-2 ring-pearl/70" : "hover:ring-2 hover:ring-line"
        }`}
      >
        <Avatar name={account.name} picture={account.picture} size={34} />
      </button>
      {open && (
        <div
          role="menu"
          className="absolute right-0 top-full mt-2 w-56 overflow-hidden rounded-xl border border-line bg-surface p-1.5 shadow-2xl shadow-black/40"
        >
          <p className="truncate px-3 pb-2 pt-1.5 text-sm font-semibold text-ink">{account.name}</p>
          {/* A plain link, so the submit page hears its tab change. */}
          <a href="/developers/apps/submit/#yours" role="menuitem" onClick={() => setOpen(false)} className={row}>
            <Line icon={LayoutGrid}>Your apps</Line>
          </a>
          <Link href="/account/" role="menuitem" onClick={() => setOpen(false)} className={row}>
            <Line icon={Settings}>Your account</Line>
          </Link>
          <button type="button" role="menuitem" onClick={signOut} disabled={busy} className={row}>
            <Line icon={LogOut}>Sign out</Line>
          </button>
          {failed && (
            <p role="alert" className="px-3 py-2 text-xs leading-relaxed text-stop">
              You’re still signed in. Try again in a moment.
            </p>
          )}
        </div>
      )}
    </div>
  );
}
