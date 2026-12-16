import { readdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const web = fileURLToPath(new URL('../', import.meta.url))
const chunks = web + 'out/_next/static/chunks/'
const styles = readdirSync(chunks).filter(name => name.endsWith('.css'))
if (styles.length !== 1) throw new Error('Build the web export and check the shared stylesheet before packaging the preview.')

export default {
  base: './',
  publicDir: false,
  resolve: { alias: { '@': web + 'src', 'site.css': chunks + styles[0] } },
  define: {
    'process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID': JSON.stringify(process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID || ''),
    'process.env.NEXT_PUBLIC_MARKETPLACE': JSON.stringify('1'),
  },
  build: { target: 'safari16' },
}
