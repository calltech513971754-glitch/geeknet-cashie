// In-app how-to guide, in Hebrew and English (switchable here, independent of the UI language).
import { useContext, useState } from "react";
import { Card } from "../components/common";
import { LangCtx } from "../i18n";

type Section = { title: string; steps: string[] };

const he: Section[] = [
  { title: "1. מה רואים בקופה הראשית", steps: [
    "המסך הראשי מציג עלות משוערת וטוקנים של היום, סוכנים פעילים והתראות.",
    "הלשוניות למעלה מסננות לפי ספק: הכל, Claude, ChatGPT/OpenAI, Gemini, Grok.",
    "ערך שלא ידוע מוצג כ\"לא ידוע\" או \"—\", אף פעם לא כאפס.",
  ] },
  { title: "2. ספירת טוקנים של Claude Code", steps: [
    "התקן את Claude Code (שורת הפקודה). ב־PowerShell:  irm https://claude.ai/install.ps1 | iex",
    "הגדרות ← \"Claude Code — טלמטריה רשמית\" ← \"הגדר (עם גיבוי)\".",
    "פתח מחדש את Claude Code. מעכשיו כל בקשה נספרת בזמן אמת.",
  ] },
  { title: "3. ספירת טוקנים של GPT (Codex) ושל Gemini CLI", steps: [
    "Codex (טרמינל, VS Code, אפליקציה): אין צורך בהגדרה. האפליקציה קוראת את קובצי השיחות ש־Codex שומר במחשב, ומציגה טוקנים, אחוז ניצול מהמנוי ומועד איפוס.",
    "Gemini CLI: הגדרות ← \"חיבור כלים\" ← Gemini CLI ← \"הגדר (עם גיבוי)\", ואז פתח מחדש את Gemini CLI.",
    "ליד כל כלי מופיע מצב אמיתי: \"נספר\", \"מחכה לנתונים\" או \"לא מחובר\".",
    "אחוז שבועי לפי מודל של Claude (למשל Fable): מופיע בכרטיס \"מנויים ומכסות\". התוכנה מריצה כל 10 דקות את הפקודה /usage של Claude Code, שלא צורכת טוקנים. אם כתוב שצריך להתחבר, הרץ בטרמינל claude auth login.",
    "שימוש באתר או באפליקציה של ChatGPT לא מדווח טוקנים. אפשר לראות בו רק את שם המודל דרך התוסף לדפדפן.",
  ] },
  { title: "4. חיבור חשבונות", steps: [
    "חשבונות ← בחר ספק ← הדבק מפתח API ← בדוק חיבור. המפתח נשמר רק במאגר האישורים של Windows.",
    "מפתח Admin (Anthropic או OpenAI) מאפשר ייבוא חיוב של כל הארגון, כולל שימוש ממחשבים אחרים ומכל מקום שמשתמש באותו מפתח API.",
  ] },
  { title: "5. מחשבים וטלפונים אחרים", steps: [
    "מחשב אחר: התקן עליו את GeekNet_Cashier ובצע את שלבים 2 ו־3. כל מחשב סופר את עצמו.",
    "כל מה שעובר דרך מפתחות API של הארגון נספר בייבוא החיוב (שלב 4), גם אם הוא רץ על מחשב או טלפון אחר.",
    "אפליקציות Claude ו־ChatGPT בטלפון במנוי אישי: הספקים לא מספקים נתוני טוקנים לשימוש כזה, ולכן אי אפשר לספור אותו.",
  ] },
  { title: "6. סוכנים ועצירה מיידית", steps: [
    "סוכנים ← מלא שם ותוכנית (למשל claude או codex) ← הפעל.",
    "ליד כל סוכן פעיל יש \"עצור מייד\": כל עץ התהליכים שלו נעצר בלי המתנה.",
    "\"עצירה מסודרת\" מבקשת מהסוכן להיסגר ואחרי 10 שניות עוצרת בכוח.",
    "מתג עצירה כללי בהגדרות עוצר מייד את כל הסוכנים המנוהלים וחוסם הפעלות חדשות.",
    "אפשר לעצור רק סוכנים שהופעלו מתוך האפליקציה. סוכן שנפתח מחוץ לה מסומן \"אין שליטה\".",
  ] },
  { title: "7. התראת לולאה (סוכן ששורף טוקנים)", steps: [
    "אם סוכן שולח שוב ושוב את אותה בקשה, צובר שגיאות או עובר את סף הטוקנים, קופץ חלון עם סירנה.",
    "\"עצור מייד\" עוצר אותו. \"זה בסדר, שימשיך\" משאיר אותו לרוץ ולא מתריע עליו שוב לזמן שנקבע.",
    "בלי תשובה, הסוכן נעצר אוטומטית בסוף הספירה (ברירת מחדל 60 שניות).",
    "בהגדרות אפשר לשנות את אורך הסירנה (ברירת מחדל 5 שניות), זמן העצירה האוטומטית, הסף, ולהפעיל \"נא לא להפריע\" (בלי סירנה).",
  ] },
  { title: "8. תקציבים", steps: [
    "תקציבים ← צור תקציב יומי או חודשי. ספים מתריעים ב־50%, 80% ו־100%.",
    "חסם קשיח עובד רק לבקשות שעוברות דרך ה־gateway המקומי.",
  ] },
  { title: "9. עדכונים", steps: [
    "האפליקציה בודקת עדכונים לבד בהפעלה וכל חצי שעה, ומתקינה רק עדכון חתום.",
    "העדכון מותקן על הגרסה הקיימת: החשבונות, המפתחות, ההגדרות וההיסטוריה נשארים. לפני כל שדרוג נשמר גיבוי אוטומטי של מסד הנתונים.",
    "עדכון לא מותקן כשיש סוכן מנוהל פעיל.",
  ] },
  { title: "10. חדשות ומבצעים", steps: [
    "בלשונית \"חדשות ומבצעים\" מרוכזים מבצעים ואיפוסי מכסות של Claude, ChatGPT, Gemini, Grok וכלים דומים: מה זה, למי, עד מתי ומה לעשות.",
    "כל מבצע חדש קופץ בחלון. החלון נשאר עד שלוחצים \"אישור צפייה\" או \"דחיית המבצע\", והמבצע הזה לא קופץ שוב במחשב הזה.",
    "כמה מבצעים יחד: עוברים ביניהם בחצים, או לוחצים \"אישור צפייה לכולם\".",
    "\"אומת בדף של היצרן\" אומר שהמידע נקרא אצל היצרן. \"לא אומת\" אומר שהוא מאתר חדשות, וכדאי לבדוק לפני שסומכים עליו.",
    "הרשימה מתעדכנת לבד כל חצי שעה. בלי אינטרנט מוצגת הרשימה האחרונה.",
    "לא רוצים חלון קופץ במחשב מסוים? מבטלים את הסימון \"חלון קופץ לכל מבצע חדש במחשב הזה\" למעלה בלשונית.",
  ] },
  { title: "11. סידור המסך, מראה ונגישות", steps: [
    "הגדרות ← \"מראה ונגישות\": ערכת נושא, צבע אישי, גופן, גודל תצוגה מ־80% עד 160%, צפיפות ושפה. כל בחירה נשמרת מייד.",
    "הסרגל התחתון: גוררים אותו לכל מקום, וליד קצה המסך הוא נצמד. בלי גרירה: לוחצים על הידית שבקצה הסרגל, או קליק ימני עליו, ובוחרים מקום, גודל, נעילה או הסתרה כשלא משתמשים.",
    "סרגל הצד: גוררים כפתור כדי לשנות סדר. קליק ימני על כפתור מזיז אותו, מסתיר אותו או מעביר את הסרגל לצד השני. במקלדת: Alt עם חץ למעלה או למטה.",
    "כפתור שהוסתר חוזר דרך הגדרות ← \"מראה ונגישות\" ← \"סרגל צד\".",
    "בחלק \"נגישות\" יש שבע אפשרויות: ניגודיות גבוהה, בלי תנועה, קו לקישורים, מסגרת בולטת, טקסט מרווח, כפתורים גדולים וצבעים לעיוורון צבעים.",
    "במקלדת: Tab עובר בין פריטים, Esc סוגר חלון או תפריט, F1 פותח את המדריך מכל מסך.",
    "\"חזרה לברירת המחדל\" מחזירה רק את החלק שפתוח עכשיו.",
  ] },
  { title: "12. דוחות, בנק שעות וגיבויים", steps: [
    "לפני שדוח ללקוח מופק או נשמר כ־PDF, השעות בו נבדקות מול השעות שאושרו. אם הן שונות, מוצגים שני המספרים והרשומות, ובוחרים: לתקן או להמשיך.",
    "דוח ישן שהשעות בו השתנו: \"הפק גרסה מתוקנת\" יוצר גרסה חדשה עם אותו מספר.",
    "כשנשארו 20% או פחות מבנק שעות, וכשהוא נגמר, נפתחת התראה פעם אחת. במסך הלקוח יש גם \"טיוטת הודעה ללקוח\", לעריכה ולהעתקה. האפליקציה לא שולחת אותה.",
    "שחזור גיבוי: הגדרות ← נתונים וגיבוי ← \"שחזר…\" ליד הגיבוי. הקובץ נבדק, הנתונים של היום נשמרים בגיבוי נוסף, והאפליקציה נפתחת מחדש.",
  ] },
  { title: "13. איפוס מכסה, סכום של כמה שיחות ותמיכה", steps: [
    "במסך הראשי כתוב ליד כל מנוי אם הוא מחובר במחשב הזה. חשבונות שלא מחוברים כאן מוצגים רק בלחיצה על \"חשבונות אחרים\".",
    "כפתור \"איפוס\" ליד המנוי מראה מתי כל מכסה מתאפסת. ב־Codex, כשיש איפוס שמור בחשבון, אפשר להשתמש בו משם. אי אפשר לבטל איפוס אחרי שבוצע.",
    "ב־Claude האיפוס נעשה רק בדף של Anthropic, והכפתור פותח אותו. Google ו־Grok לא נותנות איפוס מתוך תוכנה אחרת.",
    "סכום של כמה שיחות: במסך \"שיחות\" מסמנים שיחות ולוחצים \"חישוב הסכום\". עלות API אמיתית ואומדן של מנוי מוצגים בנפרד. אפשר לשמור את החישוב בשם.",
    "תקלה: \"תמיכה\" ← \"דיווח על תקלה\". כותבים מה קרה, מדביקים צילום מסך, מסתירים פרטים ושולחים. הדיווח מקבל מספר.",
  ] },
];

const en: Section[] = [
  { title: "1. The Main Cashier screen", steps: [
    "Shows today's estimated cost and tokens, active agents and alerts.",
    "Tabs at the top filter by provider: All, Claude, ChatGPT/OpenAI, Gemini, Grok.",
    "Unknown values are shown as \"Unknown\" or \"—\", never as zero.",
  ] },
  { title: "2. Counting Claude Code tokens", steps: [
    "Install Claude Code (the command line tool). In PowerShell:  irm https://claude.ai/install.ps1 | iex",
    "Settings → \"Claude Code — official telemetry\" → \"Set up (with backup)\".",
    "Restart Claude Code. Every request is now counted in real time.",
  ] },
  { title: "3. Counting GPT (Codex) and Gemini CLI tokens", steps: [
    "Codex (terminal, VS Code, app): no setup needed. The app reads the session files Codex keeps on this computer and shows tokens, plan usage percent and reset time.",
    "Gemini CLI: Settings → \"Connect tools\" → Gemini CLI → \"Set up (with backup)\", then restart Gemini CLI.",
    "Each tool shows its real state: \"counted\", \"waiting for data\" or \"not connected\".",
    "Claude weekly percent per model (for example Fable): shown on the \"Subscriptions & quotas\" card. Every 10 minutes the app runs Claude Code's /usage command, which uses no tokens. If it says a login is needed, run claude auth login in a terminal.",
    "The ChatGPT website and app do not report tokens; the browser extension can only show the model name.",
  ] },
  { title: "4. Connecting accounts", steps: [
    "Accounts → pick a provider → paste an API key → test. Keys are stored only in the Windows credential store.",
    "An Admin key (Anthropic or OpenAI) enables organisation-wide billing import, including usage from other computers and anything else using the same API keys.",
  ] },
  { title: "5. Other computers and phones", steps: [
    "Another computer: install GeekNet_Cashier there and do steps 2 and 3. Each computer counts its own usage.",
    "Anything that uses the organisation's API keys is counted by billing import (step 4), even from another computer or a phone.",
    "Personal-subscription Claude and ChatGPT phone apps: the providers do not expose token data for that usage, so it cannot be counted.",
  ] },
  { title: "6. Agents and Stop now", steps: [
    "Agents → enter a name and program (for example claude or codex) → Launch.",
    "Every running agent has \"Stop now\": its whole process tree is terminated with no waiting.",
    "\"Graceful stop\" asks the agent to exit, then forces it after 10 seconds.",
    "The kill switch in Settings stops every managed agent at once and blocks new launches.",
    "Only agents launched from the app can be stopped. Agents started elsewhere are marked \"No control\".",
  ] },
  { title: "7. Loop alert (an agent burning tokens)", steps: [
    "If an agent repeats the same request, piles up errors, or passes the token threshold, a popup with a siren appears.",
    "\"Stop now\" stops it. \"It's fine, let it continue\" keeps it running and silences it for the configured time.",
    "With no answer, the agent is stopped automatically when the countdown ends (default 60 seconds).",
    "In Settings you can change the siren length (default 5 seconds), the auto-stop time, the threshold, and turn on Do Not Disturb (no siren).",
  ] },
  { title: "8. Budgets", steps: [
    "Budgets → create a daily or monthly budget. Thresholds alert at 50%, 80% and 100%.",
    "A hard block works only for requests that go through the local gateway.",
  ] },
  { title: "9. Updates", steps: [
    "The app checks for updates on start and every few hours, and installs only signed updates.",
    "Updates install over the existing app: accounts, keys, settings and history are kept. The database is backed up automatically before every upgrade.",
    "An update is not installed while a managed agent is running.",
  ] },
  { title: "10. News & offers", steps: [
    "The \"News & offers\" tab collects offers and quota resets of Claude, ChatGPT, Gemini, Grok and similar tools: what it is, for whom, until when and what to do.",
    "Every new offer opens a pop-up. It stays until you press \"Mark as seen\" or \"Dismiss offer\", and that offer does not come back on this computer.",
    "Several offers at once: move between them with the arrows, or press \"Mark all as seen\".",
    "\"Confirmed on the maker's page\" means it was read at the maker. \"Not confirmed\" means it comes from a news site; check before you rely on it.",
    "The list updates by itself every half hour. Offline, the last list is shown.",
    "No pop-ups on one computer? Clear \"Pop-up for every new offer on this computer\" at the top of the tab.",
  ] },
  { title: "11. Arranging the screen, look and accessibility", steps: [
    "Settings → \"Look and accessibility\": theme, your own colour, font, display size from 80% to 160%, density and language. Every choice is saved at once.",
    "The bottom bar: drag it anywhere, and near an edge it sticks. Without dragging: press the handle at the end of the bar, or right-click the bar, and choose a place, a size, a lock, or hiding when unused.",
    "The side bar: drag a button to change the order. A right click on a button moves it, hides it, or moves the whole bar to the other side. On the keyboard: Alt with the up or down arrow.",
    "A hidden button comes back through Settings → \"Look and accessibility\" → \"Side bar\".",
    "The \"Accessibility\" part has seven choices: high contrast, no motion, underlined links, a bold frame, spaced text, large buttons and colours for colour blindness.",
    "On the keyboard: Tab moves between items, Esc closes a window or menu, F1 opens the guide from every screen.",
    "\"Back to default\" resets only the part that is open now.",
  ] },
  { title: "12. Reports, hour banks and backups", steps: [
    "Before a client report is issued or saved as PDF, its hours are checked against the approved hours. When they differ you see both numbers and the entries, and choose: fix or go on.",
    "An older report whose hours changed: \"הפק גרסה מתוקנת\" makes a new version with the same number.",
    "One alert opens when 20% or less of an hour bank is left, and one when it is used up. The client's screen also has a draft message to edit and copy. The app does not send it.",
    "Restore a backup: Settings → data and backup → \"שחזר…\" beside the backup. The file is checked, today's data is saved in another backup, and the app restarts.",
  ] },
  { title: "13. Quota resets, the sum of several chats and support", steps: [
    "The main screen says beside each subscription whether it is signed in on this computer. Accounts that are not signed in here show only after pressing \"חשבונות אחרים\".",
    "The \"איפוס\" button beside a subscription shows when each quota resets. For Codex, a reset saved in the account can be used from there. A used reset can't be taken back.",
    "Claude resets are done only on Anthropic's page, and the button opens it. Google and Grok offer no reset from another program.",
    "The sum of several chats: tick chats in the Chats screen and press \"חישוב הסכום\". Real API cost and the subscription estimate are shown apart. The sum can be saved under a name.",
    "A fault: Support, then Report a fault. Write what happened, paste a screenshot, cover details and send. The report gets a number.",
  ] },
];

export function Guide() {
  const ui = useContext(LangCtx);
  const [g, setG] = useState<"he" | "en">(ui === "en" ? "en" : "he");
  const sections = g === "he" ? he : en;
  const [sel, setSel] = useState(0);
  return (
    <div className="guide-page" dir={g === "he" ? "rtl" : "ltr"}>
      <div className="page-head row" style={{ justifyContent: "space-between" }}>
        <h2>{g === "he" ? "מדריך שימוש" : "User guide"}</h2>
        <div className="row" role="group" aria-label="Guide language">
          <button className={`btn ${g === "he" ? "primary" : ""}`} onClick={() => setG("he")}>עברית</button>
          <button className={`btn ${g === "en" ? "primary" : ""}`} onClick={() => setG("en")}>English</button>
        </div>
      </div>
      <div className="guide">
        <div className="guide-nav" role="tablist" aria-label={g === "he" ? "נושאים" : "Topics"}>
          {sections.map((s, i) => (
            <button key={s.title} role="tab" aria-selected={i === sel} className={`seg-btn ${i === sel ? "active" : ""}`} onClick={() => setSel(i)}>{s.title}</button>
          ))}
        </div>
        <Card className="guide-body" title={sections[sel].title}>
          <ol className="guide-steps">{sections[sel].steps.map((x) => <li key={x}>{x}</li>)}</ol>
        </Card>
      </div>
    </div>
  );
}
