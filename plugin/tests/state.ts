// What `archagent --json session watch` prints, cut down to what the mod reads.
export const MAIN = '/work/shop'
export const SIDE = '/work/shop.cart'

export const finding = (key: string, enforce = true) => ({
  key,
  enforce,
  path: 'src/domain/cart.ts',
  line: 3,
  message: 'domain must not import ' + key + '. Use a port.',
  fix: 'Move it to the adapter',
})

export const change = (files: number, open: ReturnType<typeof finding>[] = [], unchanged = 0) => ({
  files,
  summary: { new: open.length, worsened: 0, unchanged, improved: 0, resolved: 0, accepted: 0 },
  enforce: open.filter((f) => f.enforce).length,
  warn: open.filter((f) => !f.enforce).length,
  open,
})

const rules = { sha: '45e450fd', enforce: 4, warn: 5 }
export const place = (root: string, change: unknown, more = {}) => ({ root, rules, change, error: null, ...more })

export const overview = (worktrees: unknown[], claims: unknown[] = []) => ({ session: 's1', worktrees, claims })
