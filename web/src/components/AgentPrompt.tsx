'use client'

import { useState } from 'react'
import { Check, Copy } from 'lucide-react'
import { siteText } from './SiteI18n'

/** A long prompt to give an AI agent, with a button that copies all of it.
 * The prompt stays in English, as its commands do. Its last line, which asks
 * the agent to talk in the reader's own language, is translated, also when
 * copied. */
export function AgentPrompt({ text, talk }: { text: string; talk: string }) {
  const [copied, setCopied] = useState(false)
  return (
    <div className="overflow-hidden rounded-xl border border-line bg-bg">
      <div tabIndex={0} className="num max-h-80 overflow-y-auto p-4 text-xs leading-relaxed text-ink">
        <pre className="whitespace-pre-wrap [font-family:inherit] [overflow-wrap:anywhere]">{text}</pre>
        <p className="mt-4">{talk}</p>
      </div>
      <div className="border-t border-line p-3">
        <button
          type="button"
          onClick={() => {
            void navigator.clipboard.writeText(`${text}\n\n${siteText(talk)}\n`)
            setCopied(true)
            setTimeout(() => setCopied(false), 1500)
          }}
          className="pearl-fill flex h-11 w-full items-center justify-center gap-2 rounded-xl px-5 text-sm font-semibold"
        >
          {copied ? (
            <Check className="h-4 w-4" strokeWidth={2.5} aria-hidden />
          ) : (
            <Copy className="h-4 w-4" aria-hidden />
          )}
          <span>{copied ? 'Copied' : 'Copy the prompt'}</span>
        </button>
      </div>
    </div>
  )
}
