// In-app how-to guide, in Hebrew and English (switchable here, independent of the UI language).
import { useContext, useEffect, useState } from "react";
import { Card } from "../components/common";
import { LangCtx } from "../i18n";

type Section = { title: string; steps: string[] };

const he: Section[] = [
  { title: "1. מה רואים בקופה הראשית", steps: [
    "המסך הראשי מציג עלות משוערת וטוקנים של היום, תקציב חודשי, סוכנים פעילים והתראות.",
    "הלשוניות למעלה מסננות לפי ספק: הכל, Claude, ChatGPT / OpenAI, Gemini, Grok.",
    "ערך שלא ידוע מוצג כ\"לא ידוע\" או \"—\", אף פעם לא כאפס.",
  ] },
  { title: "2. ספירת טוקנים של Claude Code", steps: [
    "מתקינים את Claude Code (שורת הפקודה). ב־PowerShell:  irm https://claude.ai/install.ps1 | iex",
    "הגדרות ← \"חיבור כלים\" ← Claude Code ← \"הגדר ניטור וזיהוי פרויקטים (עם גיבוי)\".",
    "סוגרים את Claude Code ופותחים אותו מחדש. מעכשיו כל בקשה נספרת בזמן אמת.",
  ] },
  { title: "3. ספירת טוקנים של GPT (Codex) ושל Gemini CLI", steps: [
    "Codex (טרמינל, VS Code, אפליקציה): אין צורך בהגדרה. האפליקציה קוראת את קובצי השיחות ש־Codex שומר במחשב, ומציגה טוקנים, אחוז ניצול מהמנוי ומועד איפוס.",
    "Gemini CLI: הגדרות ← \"חיבור כלים\" ← Gemini CLI ← \"הגדר (עם גיבוי)\". אחר כך סוגרים את Gemini CLI ופותחים אותו מחדש.",
    "ליד כל כלי מופיע מצב אמיתי: \"נספר\", \"מחכה לנתונים\" או \"לא מחובר\".",
    "אחוז שבועי לפי מודל של Claude (למשל Fable) מופיע בכרטיס \"מנויים ומכסות\". האפליקציה מריצה כל 10 דקות את הפקודה /usage של Claude Code, שלא צורכת טוקנים. אם כתוב \"נדרשת התחברות\", מריצים בטרמינל claude auth login.",
    "האתר והאפליקציה של ChatGPT לא מדווחים טוקנים. באתר, התוסף לדפדפן סופר את ההודעות ומציג את שם המודל.",
  ] },
  { title: "4. חיבור חשבונות", steps: [
    "חשבונות ← \"חשבונות API וחיבורים\": בוחרים ספק וסוג חשבון, כותבים שם ולוחצים \"הוסף\".",
    "בחשבון שנוסף מדביקים מפתח API, לוחצים \"שמור מפתח\" ואחר כך \"בדוק חיבור\". המפתח נשמר רק במאגר האישורים של Windows.",
    "מפתח Admin (Anthropic או OpenAI) מאפשר ייבוא חיוב של כל הארגון, בכפתור \"ייבא חיוב (30 יום)\". הייבוא כולל גם שימוש ממחשבים אחרים, והוא מוצג להשוואה במסך \"דוחות\".",
  ] },
  { title: "5. מחשבים וטלפונים אחרים", steps: [
    "מחשב אחר: מתקינים עליו את GeekNet_Cashier ועושים את מה שכתוב בנושאים 2 ו־3. כל מחשב סופר את עצמו.",
    "כל מה שעובר דרך מפתחות API של הארגון נספר בייבוא החיוב (נושא 4), גם אם הוא רץ על מחשב או טלפון אחר.",
    "אפליקציות Claude ו־ChatGPT בטלפון במנוי אישי: הספקים לא מוסרים נתוני טוקנים לשימוש כזה, ולכן אי אפשר לספור אותו.",
  ] },
  { title: "6. סוכנים ועצירה מיידית", steps: [
    "סוכנים ← ממלאים שם ותוכנית (למשל claude או codex) ולוחצים \"הפעל\".",
    "ליד כל סוכן פעיל יש \"עצירה מיידית\": כל עץ התהליכים שלו נעצר בלי המתנה.",
    "\"עצירה מסודרת\" מבקשת מהסוכן להיסגר, ואחרי 10 שניות עוצרת אותו בכוח.",
    "הגדרות ← \"כללי ועצירה\" ← \"הפעל מתג עצירה (Kill switch)\" עוצר מייד את כל הסוכנים המנוהלים וחוסם הפעלות חדשות.",
    "אפשר לעצור רק סוכנים שהופעלו מתוך האפליקציה. סוכן שנפתח מחוץ לה מסומן \"אין שליטה\".",
  ] },
  { title: "7. התראת לולאה (סוכן ששורף טוקנים)", steps: [
    "אם סוכן שולח שוב ושוב את אותה בקשה, צובר שגיאות או עובר את סף הטוקנים, קופץ חלון עם סירנה.",
    "\"עצירה מיידית\" עוצרת אותו. \"זה בסדר, שימשיך\" משאיר אותו לרוץ, ולא תהיה התראה נוספת עליו בזמן שנקבע.",
    "בלי תשובה, הסוכן נעצר אוטומטית בסוף הספירה (ברירת המחדל: 60 שניות).",
    "בהגדרות ← \"התראת לולאה\" אפשר לשנות את אורך הסירנה (ברירת המחדל: 5 שניות), את זמן העצירה האוטומטית ואת הסף, ולהפעיל \"נא לא להפריע\" (בלי סירנה).",
  ] },
  { title: "8. תקציבים", steps: [
    "תקציבים ← ממלאים שם, תקופה (יום או חודש) ומגבלה, ולוחצים \"הוסף\". ההתראות מגיעות ב־50%, ב־80% וב־100%.",
    "חסם קשיח עובד רק לבקשות שעוברות דרך ה־gateway המקומי.",
  ] },
  { title: "9. עדכונים", steps: [
    "האפליקציה בודקת עדכונים לבד בהפעלה וכל חצי שעה, ומתקינה רק עדכון חתום. לבדיקה מיידית: \"עדכונים\" ← \"בדיקת עדכונים\".",
    "העדכון מותקן על הגרסה הקיימת: החשבונות, המפתחות, ההגדרות וההיסטוריה נשארים. לפני כל שדרוג של מסד הנתונים נשמר גיבוי אוטומטי.",
    "עדכון לא מותקן כשיש סוכן מנוהל פעיל.",
  ] },
  { title: "10. חדשות ומבצעים", steps: [
    "במסך \"חדשות ומבצעים\" (בסרגל הצד: \"מבצעים\") מרוכזים מבצעים ואיפוסי מכסות של Claude, ChatGPT, Gemini, Grok וכלים דומים: מה זה, למי, עד מתי ומה לעשות.",
    "כל מבצע חדש קופץ בחלון. החלון נשאר עד שלוחצים \"אישור צפייה\" או \"דחיית המבצע\", והמבצע הזה לא קופץ שוב במחשב הזה.",
    "כמה מבצעים יחד: עוברים ביניהם בחצים, או לוחצים \"אישור צפייה לכולם\".",
    "\"אומת בדף של היצרן\" אומר שהמידע נקרא אצל היצרן. \"לא אומת מול היצרן\" אומר שהמידע בא מאתר חדשות, וכדאי לבדוק לפני שסומכים עליו.",
    "הרשימה מתעדכנת לבד כל חצי שעה. בלי אינטרנט מוצגת הרשימה האחרונה.",
    "לא רוצים חלון קופץ במחשב מסוים? מבטלים את הסימון \"חלון קופץ לכל מבצע חדש במחשב הזה\" למעלה במסך.",
  ] },
  { title: "11. סידור המסך, מראה ונגישות", steps: [
    "הגדרות ← \"מראה ונגישות\": ערכת נושא, צבע אישי, גופן, גודל תצוגה מ־80% עד 160%, צפיפות ושפה. כל בחירה נשמרת מייד.",
    "הסרגל התחתון: גוררים אותו לכל מקום, וליד קצה המסך הוא נצמד. בלי גרירה: לוחצים על הידית שבקצה הסרגל, או קליק ימני עליו, ובוחרים מקום, גודל, \"נעילה במקום\" או \"הסתרה כשלא משתמשים\".",
    "סרגל הצד: גוררים כפתור כדי לשנות את הסדר. קליק ימני על כפתור פותח תפריט: הזזה, הסתרה או העברת הסרגל לצד השני. במקלדת: Alt עם חץ למעלה או למטה.",
    "כפתור שהוסתר חוזר דרך הגדרות ← \"מראה ונגישות\" ← \"סרגל צד\".",
    "בחלק \"נגישות\" יש שבע אפשרויות: ניגודיות גבוהה, בלי תנועה, קו תחתון לקישורים, מסגרת בולטת, טקסט מרווח, כפתורים גדולים וצבעים לעיוורון צבעים.",
    "במקלדת: Tab עובר בין פריטים, Esc סוגר חלון או תפריט, F1 פותח את המדריך מכל מסך.",
    "\"חזרה לברירת המחדל\" מחזירה רק את החלק שפתוח עכשיו.",
  ] },
  { title: "12. דוחות, בנק שעות וגיבויים", steps: [
    "דוח ללקוח: לקוחות ופרויקטים ← \"דוחות\". לפני שהדוח מופק או נשמר כ־PDF, השעות בו נבדקות מול השעות שאושרו. אם הן שונות, מוצגים שני המספרים והרשומות, ובוחרים אם לתקן או להמשיך.",
    "כל הפקה שומרת שני מסמכים: דוח פנימי, עם הכול וגם עבודת ה־AI לפי כלי, וגרסת לקוח נקייה בלי כלי AI ובלי עלויות. ב\"מה הלקוח רואה\" בוחרים מה יופיע בגרסת הלקוח, וב\"עריכת הלוגואים\" קובעים את המקום, הגודל, החיתוך והזווית של כל לוגו.",
    "שיתוף דוח: לוחצים PDF, פותחים את הקובץ, לוחצים \"אישור הקובץ\" ואז \"שיתוף\". ב־WhatsApp מדביקים את הקובץ עם Ctrl+V, ובמייל הוא כבר מצורף לטיוטה. את השליחה עושים שם, האפליקציה לא שולחת כלום.",
    "דוח ישן שהשעות בו השתנו: לוחצים \"הצגה\" ליד הדוח, \"הצגת ההבדלים\" ואז \"הפקת גרסה מתוקנת\". נוצרת גרסה חדשה עם אותו מספר דוח.",
    "כשנשארו 20% או פחות מבנק שעות, וכשהוא נגמר, מופיעה התראה אחת. בלקוחות ופרויקטים ← \"שעות ובנק שעות\" יש גם \"טיוטת הודעה ללקוח\", לעריכה ולהעתקה. האפליקציה לא שולחת אותה.",
    "שחזור גיבוי: הגדרות ← \"נתונים וגיבוי\" ← \"שחזור…\" ליד הגיבוי. הקובץ נבדק, ומוצג מה יש בו לעומת הנתונים הנוכחיים. אחרי \"שחזור והפעלה מחדש\" הנתונים הנוכחיים נשמרים בגיבוי נוסף, והאפליקציה נפתחת מחדש.",
  ] },
  { title: "13. איפוס מכסה, סכום של כמה שיחות ותמיכה", steps: [
    "במסך הראשי כתוב ליד כל מנוי אם הוא מחובר במחשב הזה. חשבונות שלא מחוברים כאן מוצגים רק אחרי לחיצה על \"חשבונות אחרים\".",
    "כפתור \"איפוס\" ליד המנוי מראה מתי כל מכסה מתאפסת. ב־Codex, כשיש איפוס שמור בחשבון, מופיעים במקומו \"איפוס עכשיו\" ו\"פרטים\". אי אפשר לבטל איפוס אחרי שבוצע.",
    "ב־Claude האיפוס נעשה רק בדף של Anthropic, ו\"פתיחת דף השימוש של Claude\" פותח אותו בדפדפן. Google ו־Grok לא מאפשרות איפוס מתוך אפליקציה אחרת.",
    "סכום של כמה שיחות: במסך \"שיחות\" מסמנים שיחות ולוחצים \"חישוב הסכום\". העלות האמיתית ב־API והאומדן לשימוש במנוי מוצגים בנפרד. אפשר לתת לחישוב שם ולשמור אותו.",
    "תקלה: \"תמיכה\" ← \"דיווח על תקלה\". כותבים מה קרה, מצרפים צילום, מסתירים בו פרטים אם צריך ולוחצים \"שליחת הדיווח\". הדיווח מקבל מספר.",
  ] },
  { title: "14. סינון לפי פרויקט וסיכום פרויקט", steps: [
    "במסך \"שיחות\" לוחצים \"סינון\" ומסמנים פרויקטים, כלים, חשבונות או תאריכים, גם כמה יחד. כל בחירה מופיעה מעל הרשימה, ולחיצה עליה מסירה אותה. הכפתור ליד שם הפרויקט בשורה משאיר רק את הפרויקט הזה.",
    "במסך הראשי, הכפתור הקטן בראש טבלת הפעילות מציג רק את הפרויקטים שבוחרים. הוא נשאר פעיל עד שמבטלים אותו או סוגרים את האפליקציה.",
    "שיוך של כמה שיחות יחד: מסמנים אותן ברשימה ולוחצים \"שיוך לפרויקט\".",
    "סיכום פרויקט: הכפתור \"סיכום פרויקט\" במסך \"שיחות\", או כפתור המחשבון ליד הפרויקט במסך \"לקוחות ופרויקטים\". הסיכום מחבר את כל החשבונות והכלים של הפרויקט, וגם כמה פרויקטים יחד.",
    "השיחות נבחרות לבד: לפי הפרויקט של השיחה, ואם אין לה פרויקט, לפי התיקייה שלה. ב\"תיקיות\" משייכים תיקייה לפרויקט. תיקייה לא משויכת לבד אף פעם.",
    "שינוי ביד: מסירים או מחזירים את הסימון ליד שיחה, או לוחצים \"הוספת שיחה אחרת\". \"חזרה לבחירה האוטומטית\" מבטלת את השינויים.",
    "ב\"מה מציגים\" בוחרים פירוטים, עמודות וסדר, והבחירה נשמרת. אפשר להעתיק את הסיכום כטקסט או לשמור אותו כקובץ CSV בתיקיית ההורדות.",
  ] },
  { title: "15. כמה חשבונות, וחשבון שהתנתק", steps: [
    "כל חשבונות Claude Code שנמצאו במחשב נבדקים יחד כל 10 דקות, וכל אחד מקבל כרטיס במסך הראשי.",
    "חשבון נוסף: לוחצים על כפתור הפלוס בכרטיס \"מנויים ומכסות\" ואז \"הוספת חשבון Claude\". נפתח חלון של Claude Code, ומתחברים בו או בדפדפן. אם הדפדפן מחובר לחשבון אחר, עוברים קודם לחשבון הרצוי.",
    "לכל חשבון שנוסף יש תיקייה נפרדת, ולכן האחרים נשארים מחוברים. כדי לעבוד איתו, מעתיקים את הפקודה שליד החשבון ומדביקים ב־PowerShell.",
    "חשבון שהתנתק מקפיץ חלון. \"חיבור מחדש\" פותח את ההתחברות של הכלי עצמו. האפליקציה לא רואה את הסיסמה. \"לא לעקוב\" מפסיק את ההתראות על החשבון הזה.",
    "ההתראה עובדת ב־Claude Code וב־Codex. ב־Antigravity היא מופיעה רק כשחשבון אחר תפס את המקום, ו־Grok לא מוסר מי מחובר.",
  ] },
];

// The buttons of screens that are only in Hebrew are named as they stand on the screen, with the meaning beside them.
const en: Section[] = [
  { title: "1. The Main Cashier screen", steps: [
    "Shows today's estimated cost and tokens, the monthly budget, active agents and alerts.",
    "Tabs at the top filter by provider: All, Claude, ChatGPT / OpenAI, Gemini, Grok.",
    "Unknown values are shown as \"Unknown\" (\"לא ידוע\") or \"—\", never as zero.",
    "Some screens are still in Hebrew only. This guide names their buttons as they appear, with the meaning in brackets.",
  ] },
  { title: "2. Counting Claude Code tokens", steps: [
    "Install Claude Code (the command line tool). In PowerShell:  irm https://claude.ai/install.ps1 | iex",
    "Settings → \"Connect tools\" → Claude Code → \"הגדר ניטור וזיהוי פרויקטים (עם גיבוי)\" (set up, with a backup).",
    "Close Claude Code and open it again. Every request is now counted in real time.",
  ] },
  { title: "3. Counting GPT (Codex) and Gemini CLI tokens", steps: [
    "Codex (terminal, VS Code, app): no setup needed. The app reads the session files Codex keeps on this computer and shows tokens, the percentage used and the reset time.",
    "Gemini CLI: Settings → \"Connect tools\" → Gemini CLI → \"הגדר (עם גיבוי)\" (set up, with a backup). Then close Gemini CLI and open it again.",
    "Each tool shows its real state: \"נספר\" (counted), \"מחכה לנתונים\" (waiting for data) or \"לא מחובר\" (not connected).",
    "Claude's weekly percentage per model (for example Fable) is on the \"מנויים ומכסות\" (subscriptions and quotas) card. Every 10 minutes the app runs Claude Code's /usage command, which uses no tokens. If it says \"נדרשת התחברות\" (sign-in needed), run claude auth login in a terminal.",
    "The ChatGPT website and app do not report tokens. On the website, the browser extension counts messages and shows the model name.",
  ] },
  { title: "4. Connecting accounts", steps: [
    "Accounts → \"חשבונות API וחיבורים\" (API accounts and connections): choose a provider and an account type, type a name and press \"הוסף\" (add).",
    "On the new account, paste an API key, press \"שמור מפתח\" (save key) and then \"בדוק חיבור\" (test connection). Keys are stored only in the Windows credential store.",
    "An Admin key (Anthropic or OpenAI) can import the billing of the whole organisation, with \"ייבא חיוב (30 יום)\" (import billing, 30 days). The import also covers other computers, and is shown for comparison on the Reports screen.",
  ] },
  { title: "5. Other computers and phones", steps: [
    "Another computer: install GeekNet_Cashier there and follow topics 2 and 3. Each computer counts its own usage.",
    "Anything that uses the organisation's API keys is counted by billing import (topic 4), even from another computer or a phone.",
    "Claude and ChatGPT phone apps on a personal subscription: the providers do not give token data for that usage, so it cannot be counted.",
  ] },
  { title: "6. Agents and Stop now", steps: [
    "Agents → enter a name and a program (for example claude or codex) and press \"הפעל\" (start).",
    "Every running agent has \"עצירה מיידית\" (stop now): its whole process tree is stopped without waiting.",
    "\"עצירה מסודרת\" (orderly stop) asks the agent to close, and forces it to stop after 10 seconds.",
    "Settings → \"General and stop\" → \"הפעל מתג עצירה (Kill switch)\" stops every managed agent at once and blocks new starts.",
    "Only agents started from the app can be stopped. Agents started elsewhere are marked \"No control\".",
  ] },
  { title: "7. Loop alert (an agent burning tokens)", steps: [
    "If an agent repeats the same request, piles up errors, or passes the token threshold, a pop-up with a siren appears.",
    "\"Stop now\" stops it. \"It's fine, let it continue\" keeps it running, with no more alerts about it for the time that was set.",
    "With no answer, the agent is stopped automatically when the countdown ends (60 seconds by default).",
    "In Settings → \"Loop alert\" you can change the siren length (5 seconds by default), the time until the automatic stop and the threshold, and turn on \"נא לא להפריע\" (do not disturb: no siren).",
  ] },
  { title: "8. Budgets", steps: [
    "Budgets → fill in a name, a period (day or month) and a limit, and press \"הוסף\" (add). Alerts come at 50%, 80% and 100%.",
    "A hard block works only for requests that go through the local gateway.",
  ] },
  { title: "9. Updates", steps: [
    "The app checks for updates by itself on start and every half hour, and installs only signed updates. To check at once: Updates → \"Check for updates\".",
    "Updates install over the existing version: accounts, keys, settings and history are kept. A backup is saved automatically before every database upgrade.",
    "An update is not installed while a managed agent is running.",
  ] },
  { title: "10. News and offers", steps: [
    "The \"News and offers\" screen (\"Offers\" on the side bar) collects offers and quota resets of Claude, ChatGPT, Gemini, Grok and similar tools: what it is, for whom, until when and what to do.",
    "Every new offer opens a pop-up. It stays until you press \"Mark as seen\" or \"Dismiss offer\", and that offer does not come back on this computer.",
    "Several offers at once: move between them with the arrows, or press \"Mark all as seen\".",
    "\"Confirmed on the maker's page\" means it was read on the maker's own page. \"Not confirmed by the maker\" means it comes from a news site, so check before you rely on it.",
    "The list updates by itself every half hour. Offline, the last list is shown.",
    "No pop-ups on one computer? Clear \"Pop-up for every new offer on this computer\" at the top of the screen.",
  ] },
  { title: "11. Arranging the screen, look and accessibility", steps: [
    "Settings → \"Look and accessibility\": theme, your own colour, font, display size from 80% to 160%, density and language. Every choice is saved at once.",
    "The bottom bar: drag it anywhere, and near an edge it sticks. Without dragging: press the handle at the end of the bar, or right-click the bar, and choose a place, a size, \"Lock in place\" or \"Hide when unused\".",
    "The side bar: drag a button to change the order. A right click on a button opens a menu: move it, hide it, or move the bar to the other side. On the keyboard: Alt with the up or down arrow.",
    "A hidden button comes back through Settings → \"Look and accessibility\" → \"Side bar\".",
    "The \"Accessibility\" part has seven choices: high contrast, no motion, underlined links, a bold frame, spaced text, large buttons and colours for colour blindness.",
    "On the keyboard: Tab moves between items, Esc closes a window or menu, F1 opens the guide from every screen.",
    "\"Back to default\" resets only the part that is open now.",
  ] },
  { title: "12. Reports, hour banks and backups", steps: [
    "Client reports: Clients and projects → \"דוחות\" (reports). Before a report is issued or saved as PDF, its hours are checked against the approved hours. When they differ you see both numbers and the entries, and choose whether to fix or go on.",
    "Every report is kept as two documents: an internal one with everything, also the AI work by tool, and a clean one for the customer without AI tools or costs. \"מה הלקוח רואה\" chooses what the customer sees, and \"עריכת הלוגואים\" sets the place, size, crop and angle of each logo.",
    "Sharing a report: press PDF, open the file, press \"אישור הקובץ\" (approve) and then \"שיתוף\" (share). In WhatsApp paste the file with Ctrl+V; in mail it is already attached to the draft. You press send there. The app sends nothing.",
    "An older report whose hours changed: press \"הצגה\" (show) beside the report, \"הצגת ההבדלים\" (show the differences) and then \"הפקת גרסה מתוקנת\" (issue a corrected version). The new version keeps the report number.",
    "One alert appears when 20% or less of an hour bank is left, and one when it is used up. Clients and projects → \"שעות ובנק שעות\" (hours and hour bank) also has \"טיוטת הודעה ללקוח\" (draft message to the client), to edit and copy. The app does not send it.",
    "Restore a backup: Settings → \"Data and backup\" → \"שחזור…\" (restore) beside the backup. The file is checked, and you see what is in it next to the current data. After \"שחזור והפעלה מחדש\" (restore and restart) the current data is saved in another backup, and the app restarts.",
  ] },
  { title: "13. Quota resets, the sum of several chats and support", steps: [
    "The main screen says beside each subscription whether it is signed in on this computer. Accounts that are not signed in here are shown only after pressing \"חשבונות אחרים\" (other accounts).",
    "The \"איפוס\" (reset) button beside a subscription shows when each quota resets. For Codex, when a reset is saved in the account, \"Reset now\" and \"פרטים\" (details) appear instead. A used reset can't be taken back.",
    "Claude resets are done only on Anthropic's page, and \"פתיחת דף השימוש של Claude\" (open Claude's usage page) opens it in the browser. Google and Grok offer no reset from another program.",
    "The sum of several chats: tick chats on the Chats screen and press \"חישוב הסכום\" (add up). The real API cost and the estimate for subscription use are shown apart. The sum can be saved under a name.",
    "A fault: \"Support\" → \"Report a fault\". Write what happened, attach a picture, cover details in it if needed and press \"Send the report\". The report gets a number.",
  ] },
  { title: "14. Filter by project and the project summary", steps: [
    "On the Chats screen press \"סינון\" (filter) and tick projects, tools, accounts or dates, several together if needed. Every choice stands above the list, and a click on it removes it. The button beside the project name in a row keeps only that project.",
    "On the main screen, the small button above the activity table shows only the projects you choose. It stays until you remove it or close the app.",
    "Several chats to one project: tick them in the list and press \"שיוך לפרויקט\" (assign to a project).",
    "The project summary: \"סיכום פרויקט\" (project summary) on the Chats screen, or the calculator beside a project on Clients and projects. It adds up all the accounts and tools of the project, or of several projects.",
    "Chats are chosen automatically: by the project of the chat, and without one, by its folder. Under \"תיקיות\" (folders) you assign a folder to the project. A folder is never assigned by itself.",
    "Changes by hand: untick or tick a chat, or press \"הוספת שיחה אחרת\" (add another chat). \"חזרה לבחירה האוטומטית\" (back to the automatic choice) undoes them.",
    "Under \"מה מציגים\" (what to show) choose break-downs, columns and order. The choice is kept. The summary can be copied as text or saved as a CSV file in the Downloads folder.",
  ] },
  { title: "15. Several accounts, and a disconnected one", steps: [
    "All Claude Code accounts found on the computer are checked together every 10 minutes, and each has a card on the main screen.",
    "One more account: press the plus button on the subscriptions card and then \"Add a Claude account\". A Claude Code window opens; sign in there or in the browser. If the browser is signed in to another account, switch to the right one first.",
    "Each added account has a folder of its own, so the others stay connected. To work with it, copy the command beside the account and paste it in PowerShell.",
    "A disconnected account opens a window. \"Connect again\" opens the tool's own sign-in. The app never sees the password. \"Stop following\" ends the notices about that account.",
    "The notice works for Claude Code and Codex. For Antigravity it comes only when another account takes the place, and Grok does not say who is signed in.",
  ] },
];

export function Guide() {
  const ui = useContext(LangCtx);
  const [g, setG] = useState<"he" | "en">(ui === "en" ? "en" : "he");
  // another language of the app while the guide is open: the guide follows it
  useEffect(() => { setG(ui === "en" ? "en" : "he"); }, [ui]);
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
