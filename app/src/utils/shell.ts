const PLAIN_PATH = /^[\w@%+=:,./-]+$/;

export function quoteForShell(path: string) {
  return PLAIN_PATH.test(path) ? path : `'${path.replaceAll("'", "'\\''")}'`;
}
