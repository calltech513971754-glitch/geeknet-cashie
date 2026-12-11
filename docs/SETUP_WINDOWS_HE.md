# התקנה ב־Windows 11 — GeekNet_Cashier

> גרסה 0.1.0 אינה חתומה. Windows SmartScreen עשוי להציג אזהרה ("Windows protected your PC") — לחץ "More info" ואז "Run anyway" רק אם הורדת את הקובץ מה־artifact של ה־CI במאגר.

1. **הורדה**: במאגר ב־GitHub → Actions → הריצה האחרונה של `ci` על הענף → Artifacts → `GeekNet_Cashier-windows-unsigned-…`. בתוך ה־zip יש קובץ `…-setup.exe` (NSIS), קובץ `.msi` ו־`geeknet-native-host.exe`.
2. **התקנה**: הפעל את `setup.exe` (התקנה למשתמש הנוכחי, ללא הרשאות מנהל). WebView2 קיים ב־Windows 11.
3. **הפעלה**: GeekNet_Cashier נפתח עם סמל במגש המערכת ליד השעון. סגירת החלון מסתירה אותו; הניטור ממשיך עד "יציאה מלאה" בתפריט המגש.
4. **Claude Code**: הגדרות → "Claude Code — טלמטריה רשמית" → "הגדר (עם גיבוי)". הקובץ `%USERPROFILE%\.claude\settings.json` מגובה לפני שינוי. אם קיים יעד טלמטריה אחר, הוא לא יוחלף בלי אישורך. הפעל מחדש את Claude Code.
   חלופה: מסך "סוכנים" → הפעל `claude` תחת בקרה (הטלמטריה מוזרקת לריצה זו בלבד, והעצירה פועלת עליה).
5. **חשבונות API**: מסך "חשבונות" → הוסף חשבון → הדבק מפתח → "בדוק חיבור" (ללא קריאת מודל, ללא עלות). המפתח נשמר ב־Windows Credential Manager.
6. **תוסף Chrome** (אופציונלי):
   - `chrome://extensions` → Developer mode → Load unpacked → תיקיית `extension` מהמאגר. העתק את ה־ID של התוסף.
   - העתק את `geeknet-native-host.exe` לתיקייה קבועה (למשל `%LOCALAPPDATA%\GeekNet_Cashier\`).
   - PowerShell: `powershell -ExecutionPolicy Bypass -File extension\install-native-host.ps1 -ExtensionId <ID> -HostExe "<נתיב ל-geeknet-native-host.exe>"`
   - התוסף פועל רק ב־chatgpt.com, claude.ai, gemini.google.com, grok.com ומציג רק את שם המודל הגלוי.
7. **WSL / Docker**: מסך "מחשבים" → "בדוק". בגרסה זו זיהוי בלבד; אין שליטה ואין כיבוי גורף.
8. **הסרה**: Settings → Apps → GeekNet_Cashier → Uninstall. הנתונים נשארים ב־`%APPDATA%\net.geeknet.cashier` עד שתמחק אותם; מפתחות ב־Credential Manager תחת `GeekNet_Cashier`.
