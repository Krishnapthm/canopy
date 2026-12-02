export function manifestFingerprint(content: string): string {
  const { package: pkg = {} } = Bun.TOML.parse(content) as { package?: Record<string, unknown> };
  return JSON.stringify({ name: pkg.name ?? null, license: pkg.license ?? null, "license-file": pkg["license-file"] ?? null });
}
