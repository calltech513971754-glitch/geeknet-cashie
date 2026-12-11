// Capability matrix: what each provider × channel can really do in THIS build, by test status.
// Kept in sync with docs/CAPABILITIES.md. Never mark something "tested" without evidence.

export type CapStatus = "tested" | "fixture" | "unverified" | "planned" | "unsupported";

export const capLabel: Record<CapStatus, string> = {
  tested: "מומש ונבדק",
  fixture: "נבדק מול נתוני דוגמה (לא מול ספק חי)",
  unverified: "מומש, לא אומת בסביבה זו",
  planned: "מתוכנן, לא מומש",
  unsupported: "הספק לא חושף / לא נתמך",
};

export interface CapRow {
  provider: string;
  channel: string;
  measure: CapStatus;
  actualModel: CapStatus;
  billing: CapStatus;
  subscription: CapStatus;
  history: CapStatus;
  destination: CapStatus;
  stop: CapStatus;
  hardBudget: CapStatus;
  note: string;
}

export const capabilities: CapRow[] = [
  { provider: "anthropic", channel: "Claude Code (CLI)", measure: "fixture", actualModel: "fixture", billing: "fixture", subscription: "unsupported", history: "unsupported", destination: "planned", stop: "unverified", hardBudget: "unsupported",
    note: "טלמטריה רשמית OTLP/http-json ל־collector מקומי. עלות = אומדן של Claude Code עצמו, לא חשבונית מנוי. עצירה רק לריצה שהופעלה דרך המערכת (נבדק בלינוקס; ב־Windows לא נבדק על מחשב אמיתי). היסטוריה רק מרגע ההגדרה." },
  { provider: "anthropic", channel: "API", measure: "planned", actualModel: "planned", billing: "unverified", subscription: "unsupported", history: "planned", destination: "planned", stop: "planned", hardBudget: "planned",
    note: "בדיקת מפתח ללא עלות (GET /v1/models). נרמול usage נבדק. מפתח Admin לבדיקת דוח usage ארגוני. איסוף בקשות ו־gateway מבוקר טרם מומשו." },
  { provider: "anthropic", channel: "claude.ai (דפדפן)", measure: "unverified", actualModel: "unverified", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "planned", hardBudget: "unsupported",
    note: "תוסף Chrome קורא רק שם מודל מוצג בעמודים מאושרים. אין טוקנים, אין cookies." },
  { provider: "openai", channel: "API", measure: "planned", actualModel: "planned", billing: "unverified", subscription: "unsupported", history: "planned", destination: "planned", stop: "planned", hardBudget: "planned",
    note: "בדיקת מפתח ללא עלות (GET /v1/models). Admin key לבדיקת /v1/organization/costs. נרמול Chat Completions ו־Responses נבדק." },
  { provider: "openai", channel: "ChatGPT (דפדפן)", measure: "unverified", actualModel: "unverified", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "planned", hardBudget: "unsupported",
    note: "מציג את שם המודל הנראה. Auto ללא מזהה = 'אוטומטי — המודל בפועל לא ידוע'. אין הסקת טוקנים מאורך טקסט." },
  { provider: "google", channel: "Gemini API", measure: "planned", actualModel: "planned", billing: "unsupported", subscription: "unsupported", history: "planned", destination: "planned", stop: "planned", hardBudget: "planned",
    note: "בדיקת מפתח ללא עלות (GET models). נרמול usageMetadata נבדק (thoughts נפרד מ־candidates). Vertex AI ומנוי צרכני אינם מכוסים." },
  { provider: "google", channel: "Gemini (דפדפן)", measure: "unverified", actualModel: "unverified", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "planned", hardBudget: "unsupported",
    note: "תוסף Chrome בעמודים מאושרים בלבד." },
  { provider: "xai", channel: "API", measure: "planned", actualModel: "planned", billing: "unsupported", subscription: "unsupported", history: "planned", destination: "planned", stop: "planned", hardBudget: "planned",
    note: "בדיקת מפתח ללא עלות (GET /v1/api-key). reasoning_tokens נפרד מ־completion_tokens לפי דוגמת התיעוד." },
  { provider: "xai", channel: "Grok (דפדפן)", measure: "unverified", actualModel: "unverified", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "planned", hardBudget: "unsupported",
    note: "grok.com בלבד. מכסת מנוי לא נחשפת = 'לא זמינה'." },
];
