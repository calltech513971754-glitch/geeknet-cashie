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
  { provider: "anthropic", channel: "Claude Code (CLI)", measure: "tested", actualModel: "tested", billing: "tested", subscription: "tested", history: "unsupported", destination: "planned", stop: "unverified", hardBudget: "unsupported",
    note: "נבדק על המחשב של בעל העסק (14.12.2026, Claude Code 2.1.345 שבתוך אפליקציית Claude): בקשות, מודל, טוקנים ואומדן עלות נקלטים בזמן אמת, ומכסות 5 שעות/שבועי מוצגות. שם שיחה ותיקיית פרויקט נקראים גם מקובץ השיחה ש־Claude Code שומר (ai-title / custom-title / cwd), כך שגם שיחות ישנות מקבלות שם. שיחה שנמצאת רק בקובץ (למשל תוסף VS Code בלי hooks/טלמטריה) נכנסת לרשימת השיחות עם זמנים, שם, תיקייה וערוץ, בלי טוקנים (נבדק מול קובץ לדוגמה בלבד). טלמטריה רשמית OTLP/http-json ל־collector מקומי. עלות = אומדן של Claude Code עצמו, לא חשבונית מנוי. ON/OFF למנוי: hook רשמי (UserPromptSubmit/PreToolUse) חוסם הודעות וכלים חדשים של מנוי כבוי — נבדק מול שרת מקומי, לא מול Claude Code אמיתי; אם האפליקציה סגורה ה־hook נכשל ו־Claude Code ממשיך. עצירה רק לריצה שהופעלה דרך המערכת (נבדק בלינוקס; ב־Windows לא נבדק על מחשב אמיתי). לכל שיחה של Claude Code (גם לשונית Code באפליקציית Claude): עצור עכשיו / השהה / העבר לסשן חדש דרך ה־hook (continue:false) — נבדק מול שרת מקומי בלבד; נכנס לתוקף בצעד הבא של Claude, לא באמצע כתיבת טקסט. היסטוריה רק מרגע ההגדרה. מכסת מנוי (Pro/Max/Ultra): אחוז ניצול ומועד איפוס של חלון 5 שעות והשבועי, ושם השיחה — דרך שורת הסטטוס של Claude Code; נבדק בהרצת סקריפט אמיתית בלינוקס, לא על Windows אמיתי." },
  { provider: "anthropic", channel: "API", measure: "fixture", actualModel: "fixture", billing: "unverified", subscription: "unsupported", history: "planned", destination: "fixture", stop: "planned", hardBudget: "fixture",
    note: "דרך ה־gateway המקומי (אופציונלי, ANTHROPIC_BASE_URL): שימוש מהתשובה האמיתית כולל זרם SSE; נבדק מול שרת דמה מקומי, לא מול הספק החי. חסם תקציב קשיח ומתג עצירה נבדקים לפני שליחה. עלות = אומדן ממחירון רשמי מתוארך." },
  { provider: "anthropic", channel: "claude.ai (דפדפן)", measure: "fixture", actualModel: "unverified", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "planned", hardBudget: "unsupported",
    note: "תוסף Chrome קורא רק שם מודל מוצג בעמודים מאושרים. אין טוקנים, אין cookies." },
  { provider: "openai", channel: "Codex (CLI / VS Code / app)", measure: "fixture", actualModel: "fixture", billing: "unverified", subscription: "fixture", history: "fixture", destination: "planned", stop: "unverified", hardBudget: "unsupported",
    note: "קריאה בלבד של קובצי השיחות ש־Codex שומר במחשב (‎~/.codex/sessions): טוקנים לכל בקשה, אחוז ניצול מהמנוי ומועד איפוס, בלי תוכן השיחה. אפשר להוסיף גם טלמטריה רשמית (OTLP) לדיווח מיידי. נבדק מול נתוני דוגמה בלבד, לא מול Codex אמיתי. עלות = אומדן ממחירון. היסטוריה: 8 הימים האחרונים. שם השיחה: השם שנתתם ב־Codex (session_index.jsonl) ואם אין – תחילת ההודעה הראשונה, כמו ש־Codex עצמו מציג; פרויקט = שם תיקיית העבודה; מקור = אפליקציה / CLI / VS Code." },
  { provider: "google", channel: "Gemini CLI", measure: "fixture", actualModel: "fixture", billing: "unverified", subscription: "unsupported", history: "unsupported", destination: "planned", stop: "unverified", hardBudget: "unsupported",
    note: "טלמטריה רשמית של Gemini CLI (OTLP/http, אירוע gemini_cli.api_response) ל־collector מקומי, מוגדרת בהגדרות. נבדק מול נתוני דוגמה בלבד. לפי Google, מאז 18.6.2026 Gemini CLI משרת רק מפתח API בתשלום או רישיון ארגוני; מנויי Antigravity נמדדים בשורה של Antigravity CLI." },
  { provider: "google", channel: "Gemini · Antigravity (התוכנה)", measure: "unsupported", actualModel: "unsupported", billing: "unsupported", subscription: "unverified", history: "unsupported", destination: "unsupported", stop: "unsupported", hardBudget: "unsupported",
    note: "מתג בהגדרות, כבוי כברירת מחדל: קריאת אחוז המכסה ומועד האיפוס מהשרת המקומי של Antigravity (127.0.0.1), כמו כלים אחרים. Google לא מתירה גישה כזו; עלול להישבר בעדכון. נבדק מול נתוני דוגמה בלבד." },
  { provider: "google", channel: "Gemini · Antigravity CLI", measure: "fixture", actualModel: "fixture", billing: "unsupported", subscription: "fixture", history: "unsupported", destination: "unsupported", stop: "unsupported", hardBudget: "unsupported",
    note: "שורת הסטטוס הרשמית של Antigravity CLI (מוגדרת בהגדרות): אחוז מכסה ומועד איפוס לכל קבוצת מודלים, שם שיחה, מודל, וטוקנים לפי הסכום המצטבר של השיחה. בנוסף, כל 5 דקות האפליקציה מריצה את הפקודה הרשמית agy usage --json (בלי שיחה ובלי טוקנים) ומעדכנת את המכסה גם כשה-CLI סגור. שורת הסטטוס פועלת רק בתוך שיחה אינטראקטיבית של agy. ההתקנה, ההתחברות והפלט של agy usage נבדקו על מחשב אמיתי (CLI 1.6.1); הקריאה האוטומטית נבדקה מול הפלט האמיתי כנתוני דוגמה. Antigravity IDE והאתר: Google לא מאפשרת גישה של צד שלישי, ולכן לא נמדדים." },
  { provider: "xai", channel: "מנוי Grok (Plus ומעלה)", measure: "unsupported", actualModel: "unsupported", billing: "unsupported", subscription: "fixture", history: "unsupported", destination: "unsupported", stop: "unsupported", hardBudget: "unsupported",
    note: "האחוז השבועי ומועד האיפוס נקראים מהטקסט הגלוי בדף Usage & Billing של Grok, כשהוא פתוח בדפדפן עם התוסף (0.2.6). נשלחים רק האחוז, יום האיפוס ושם המנוי, בלי כרטיס, כתובת או מייל. Grok לא מציג שעת איפוס, ולכן היא נשמרת כחצות UTC של אותו יום. אין API רשמי. נבדק רק מול צילום מסך של הדף. Grok Bot לא כלול במנוי Plus." },
  { provider: "openai", channel: "API", measure: "fixture", actualModel: "fixture", billing: "unverified", subscription: "unsupported", history: "planned", destination: "fixture", stop: "planned", hardBudget: "fixture",
    note: "דרך ה־gateway (OPENAI_BASE_URL): Chat ו־Responses. בזרם Chat השימוש ידוע רק עם stream_options.include_usage, אחרת \"לא ידוע\". נבדק מול נתוני דוגמה בלבד." },
  { provider: "openai", channel: "ChatGPT (דפדפן)", measure: "fixture", actualModel: "unverified", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "planned", hardBudget: "unsupported",
    note: "מציג את שם המודל הנראה. Auto ללא מזהה = 'אוטומטי — המודל בפועל לא ידוע'. אין הסקת טוקנים מאורך טקסט. תוסף 0.2.5: שם השיחה = כותרת הטאב, מזהה השיחה מהכתובת, ושם הדפדפן (Chrome/Edge). נבדק מול דף דוגמה בלבד. תוכנת ChatGPT לשולחן העבודה: מצב Work נספר כמו Codex עם טוקנים אמיתיים; מצב Chat – שם השיחה והזמן מקטלוג השיחות המקומי (‎~/.codex/sqlite/codex.db), טוקנים ומודל 'לא ידוע'. נבדק על המחשב של בעל העסק 18.12.2026." },
  { provider: "google", channel: "Gemini API", measure: "fixture", actualModel: "fixture", billing: "unverified", subscription: "unsupported", history: "planned", destination: "fixture", stop: "planned", hardBudget: "fixture",
    note: "דרך ה־gateway: generateContent ו־streamGenerateContent; usageMetadata האחרון נלקח (מצטבר, לא מסוכם). נבדק מול נתוני דוגמה בלבד." },
  { provider: "google", channel: "Gemini (דפדפן)", measure: "fixture", actualModel: "unverified", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "planned", hardBudget: "unsupported",
    note: "תוסף Chrome בעמודים מאושרים בלבד." },
  { provider: "google", channel: "Gemini (אפליקציה למחשב)", measure: "unsupported", actualModel: "unsupported", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "unsupported", hardBudget: "unsupported",
    note: "נבדק על המחשב של בעל העסק (16.12.2026, Gemini 1.27.4): אפליקציית Electron עם Chromium משלה, כך שתוסף Chrome לא רץ בה; אין בה קובץ שימוש או הודעות מקומי ואין טלמטריה מתועדת. האפליקציה רק מזהה שהיא מותקנת ומסבירה למה לא נספר כלום. פתיחת עמוד באתר בלי לשלוח הודעה לא נספרת כבקשה." },
  { provider: "xai", channel: "API", measure: "fixture", actualModel: "fixture", billing: "unverified", subscription: "unsupported", history: "planned", destination: "fixture", stop: "planned", hardBudget: "fixture",
    note: "דרך ה־gateway (base_url של הלקוח): Chat ו־Responses בפורמט OpenAI; reasoning נפרד מ־completion. נבדק מול נתוני דוגמה בלבד." },
  { provider: "xai", channel: "Grok Build (תוכנה)", measure: "tested", actualModel: "tested", billing: "unsupported", subscription: "unsupported", history: "unverified", destination: "unsupported", stop: "unsupported", hardBudget: "unsupported",
    note: "נספר לבד, בלי הגדרה, קריאה בלבד. צ'אטים חדשים: מהלוג של התוכנה (~/.grok/agent-host-daemon/daemon.log) – טוקנים אמיתיים לכל קריאה למודל (כניסה, יציאה, מטמון), מודל ושם השיחה (sessions/<id>/meta.json). צ'אטים ישנים (קובץ המצב של Cursor): הודעה = בקשה, טוקנים 'לא ידוע'. שורת DEBUG לא מתועדת; נבדק על המחשב של בעל העסק (14.12.2026). קריאות סיווג קצרות נרשמות בלי טוקנים, ולכן הסכום יכול להיות מעט נמוך." },
  { provider: "xai", channel: "Grok Build CLI", measure: "fixture", actualModel: "fixture", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "unverified", hardBudget: "unsupported",
    note: "טלמטריה רשמית של Grok Build CLI (OTLP protobuf, אירוע grok_code.api_request) ל־collector מקומי, מוגדרת בהגדרות. טוקנים לכל בקשה ומודל. נבדק מול נתוני דוגמה בלבד, לא מול הכלי עצמו." },
  { provider: "xai", channel: "Grok (דפדפן)", measure: "fixture", actualModel: "unverified", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "planned", hardBudget: "unsupported",
    note: "grok.com בלבד, דרך תוסף הדפדפן: כל הודעה שנשלחת = בקשה אחת, טוקנים לא ידועים. מכסת מנוי לא נחשפת = 'לא זמינה'." },
  { provider: "xai", channel: "Grok Bot (סוכנים בענן)", measure: "unsupported", actualModel: "unsupported", billing: "unsupported", subscription: "fixture", history: "unsupported", destination: "unsupported", stop: "unsupported", hardBudget: "unsupported",
    note: "סוכנים שרצים במחשב ענן של xAI, לא כלולים ב־Free או Plus. האחוז השבועי ומועד האיפוס נקראים מקובץ המטמון המקומי של אפליקציית Grok Bot עצמה (weekly-usage.cache ב־%APPDATA%\\Grok Bot), בלי שיחות ובלי פרטי כניסה. הפורמט לא מתועד; נבדק מול קובץ אמיתי אחד במחשב הלקוחה (מנוי Super). אין ספירת הודעות או טוקנים, אין שליטה ואין ON/OFF." },
  { provider: "anthropic", channel: "Claude Duet", measure: "unsupported", actualModel: "unsupported", billing: "unsupported", subscription: "fixture", history: "unsupported", destination: "unsupported", stop: "unsupported", hardBudget: "unsupported",
    note: "הקרדיט השבועי של Duet ומגבלת 24 השעות נקראים מהטקסט הגלוי בדף השימוש של Claude, כשהוא פתוח בדפדפן עם התוסף (0.2.7), בממשק באנגלית. נשלחים רק הסכומים, האחוז השבועי ומועדי האיפוס. הנתון נשמר רק כשהשבוע שבדף מתאים לחשבון Claude אחד שמוכר כאן. לפי Anthropic הקרדיט ניתן עד 8.1.2027, ואחריו Duet משתמש במכסה של המנוי. נבדק מול הטקסטים של הדף האמיתי כנתוני דוגמה; התוסף עצמו עוד לא נבדק על הדף האמיתי." },
  { provider: "openai", channel: "ChatGPT Dot", measure: "unsupported", actualModel: "unsupported", billing: "unsupported", subscription: "unsupported", history: "unsupported", destination: "unsupported", stop: "unsupported", hardBudget: "unsupported",
    note: "לפי OpenAI יש לו מכסה נפרדת, שהגודל שלה לא מפורסם ואין דרך רשמית לקרוא כמה נשאר. משימות שהוא פותח ב־Work או ב־Codex נספרות במכסה הרגילה. עוד לא ראינו קובץ של משימה כזאת, ולכן לא ידוע אם אפשר לזהות אותה." },
];
