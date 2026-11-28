'use client'

import { useEffect } from 'react'

/** The command line, HiveOS and Docker moved from Get started to Advanced:
 * links to their old places, as /try/#hiveos, go on to the new ones. */
export function ToAdvanced() {
  useEffect(() => {
    const moved = ['#cli', '#hiveos', '#docker']
    if (moved.includes(window.location.hash)) window.location.replace(`/advanced/${window.location.hash}`)
  }, [])
  return null
}
