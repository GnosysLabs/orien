/** Whether this browser was signed in when it was last here, and the picture
 * its top bar showed. A page starts from this, so its bar is drawn right at
 * once instead of signed out until the account answers. Only what the bar
 * looks like hangs on it: the server decides who is signed in. */
const KEY = 'orien_member'

/** Runs in the page's head, before anything is drawn (app/layout.tsx). The
 * mark it leaves shows `if-member` and hides `if-guest` (globals.css). */
export const MEMBER_SCRIPT = `try{var m=localStorage.getItem('${KEY}');if(m!==null){var r=document.documentElement;r.dataset.member='';if(/^(\\/api\\/market\\/images\\/[\\w.-]+|data:image\\/svg\\+xml[^"\\\\]*)$/.test(m))r.style.setProperty('--member-picture','url("'+m+'")')}}catch(e){}`

/** Keeps what the next page starts from: the picture's address, or null once signed out. */
export function rememberMember(picture: string | null) {
  const root = document.documentElement
  try {
    if (picture === null) localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, picture)
  } catch {
    // Without storage the bar waits for the account, as it used to.
  }
  if (picture === null) {
    delete root.dataset.member
    root.style.removeProperty('--member-picture')
  } else {
    root.dataset.member = ''
  }
}
