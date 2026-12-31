// The app's own source files as text, for the tests that read them: "pages/Home.tsx" → its text.
const raw = import.meta.glob("../**/*.{ts,tsx,css}", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
export const sources: Record<string, string> = Object.fromEntries(Object.entries(raw).filter(([k]) => !k.startsWith("./")).map(([k, v]) => [k.replace("../", ""), v]));
