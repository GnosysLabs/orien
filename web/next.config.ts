import { existsSync } from 'node:fs'
import { join } from 'node:path'
import type { NextConfig } from 'next'
import networkMap from './src/lib/netviz.json'

for (const asset of [networkMap.js, networkMap.css]) {
  if (!existsSync(join(__dirname, 'public', asset))) {
    throw new Error(`Network map asset ${asset} is missing. Publish the map assets and netviz.json together.`)
  }
}

const nextConfig: NextConfig = {
  output: 'export',
  trailingSlash: true,
  images: { unoptimized: true },
  poweredByHeader: false,
  // The development badge sits over the sidebar's foot; the live site never has it.
  devIndicators: false,
  turbopack: {
    rules: {
      '*.css': {
        loaders: ['@tailwindcss/turbopack'],
        as: '*.css',
      },
    },
  },
}

export default nextConfig
