import { readFileSync, writeFileSync } from 'node:fs'

const [, , manifestPath, version, platform, url, signaturePath] = process.argv
if (!manifestPath || !version || !platform || !url || !signaturePath) {
  console.error('usage: merge-latest-json.mjs <manifest> <version> <platform> <url> <signature-file>')
  process.exit(1)
}

const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'))
const signature = readFileSync(signaturePath, 'utf8').trim()
manifest.version = version
manifest.platforms ??= {}
manifest.platforms[platform] = { signature, url }
writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`)