# Cotes — заметки

Заметки с Markdown, поиском и синхронизацией через ваш Google Drive.

## Описание

Запишите идею на телефоне и продолжите на компьютере. Cotes сохраняет изменения по мере ввода и работает без интернета. Чтобы видеть одни и те же заметки на Windows и Android, войдите в один аккаунт Google. Cotes использует скрытую папку приложения в вашем Google Drive.

Закрепите важные заметки и расставьте их мышью. Остальные можно отсортировать по названию, дате создания или последней правке. Найдите запись по словам или выберите тег в боковой панели.

Меняйте ширину списка и редактора, включайте режим фокуса и открывайте Markdown для чтения. Выберите светлую, тёмную или системную тему. Звуки действий и анимации отключаются по отдельности.

Импортируйте тексты и Markdown, в том числе из ZIP. Сохраните всю коллекцию в виде архива Markdown или резервной копии Cotes в JSON.

Без рекламы и подписок. Для работы с локальными заметками аккаунт не нужен.

## Что нового

0.9.2 — ранняя версия Cotes для Windows 10 и 11 x64. Перед первой синхронизацией рекомендуем сделать резервную копию на телефоне.

## Материалы для карточки

- [Светлая тема](screenshots/windows-light.png)
- [Тёмная тема](screenshots/windows-dark.png)
- [Конфиденциальность](https://github.com/dantemorrigan/Cotes/blob/main/PRIVACY.md)
- [Поддержка](https://github.com/dantemorrigan/Cotes/issues)

## Упаковка для Partner Center

Используйте ZIP с настроенным входом Google. Сборка CI предназначена для автономных проверок. Поместите ZIP и его файл .sha256 рядом с папкой store. Из каталога windows запустите в PowerShell команду с тремя значениями из Product identity. Если зарезервировано другое название, передайте также -DisplayName.

```powershell
.\store\Pack.ps1 -Name 'Package/Identity/Name' -Publisher 'CN=...' -PublisherDisplayName 'Package/Properties/PublisherDisplayName'
```

Скрипт использует MakeAppx из Windows SDK или загружает инструменты из Microsoft NuGet с проверкой SHA-256. Он создаёт MSIX x64, распаковывает его и сверяет каждый файл. Версия приложения 0.9.2. Версия пакета 1.0.902.0 соответствует [правилам Store](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements). Поддерживается Windows 10 1903 и новее. Подпись для распространения ставит Microsoft Store. Тестовая идентичность из манифеста годится только для CI.

## Для сертификации

Cotes is a native Rust Win32 notes editor. It uses runFullTrust for the standard desktop window, notification area, Windows DPAPI, file dialogs and an optional browser-based OAuth callback on loopback. It does not require elevation. unvirtualizedResources keeps the user’s local notes, library locator, settings and DPAPI session in the same per-user location across Store reinstalls and portable launches. Registry virtualization remains enabled.

The interface supports English and Russian. Click «Новая заметка», enter a title and text, close and reopen the app. «Настройки → Файлы» provides backup and export. Local features work offline without an account. Optional Google Drive sync requires a Google account and uses only the app data folder. Use a dedicated test account without personal notes.
