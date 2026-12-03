# Sonbola (سنبلة)

Sonbola runs a bakery from one Windows PC, with an Android tablet as the cash register and an Android phone for the
manager. The PC keeps all the records. The tablet and phone connect to it over the bakery's Wi-Fi.

- **PC:** ingredients and stock, recipes and product costs, purchases and what you owe suppliers, production and
  bakers' pay, payroll, expenses, the oven's diesel, daily sales, a dashboard and profit reports.
- **Tablet (POS):** selling and cash-drawer shifts. It keeps selling if the Wi-Fi or the PC goes down and catches up
  when the connection comes back.
- **Phone (manager):** today's numbers at a glance, quick entries (sales, expenses, production, diesel) and stock levels.

The apps are in Arabic. Payments are cash.

<p>
  <img src="docs/screenshots/pos-tablet.png" alt="The POS tablet: products with prices and stock, and a cart with 0.75 kg of كعك" width="68%">
  <img src="docs/screenshots/manager-phone.png" alt="The manager phone: today's sales, the open shift and expenses" width="22%">
</p>

## What you need

- **A Windows 10 or 11 PC** that stays on while the bakery is open.
- **An Android tablet** (Android 9 or newer) for the counter.
- **An Android phone** (Android 9 or newer) for the manager. This is optional.
- **One Wi-Fi network** that all of them join. Internet is not required.

## Download

Get the files from the [latest release](https://github.com/shadyhamady/sonbola/releases/latest):

| File | Install on |
|---|---|
| `Sonbola_<version>_windows_x64-setup.exe` | The PC. A small download; fetches a Windows component if it's missing. |
| `Sonbola_<version>_x64-offline-setup.exe` | The PC, if it has no internet. Larger, but installs without a connection. |
| `Sonbola-POS_<version>.apk` | The tablet. |
| `Sonbola-Manager_<version>.apk` | The manager's phone. |

Always install the **same version** on the PC, the tablet and the phone.

## Install

**On the PC:** run the setup file. If Windows shows "Windows protected your PC", choose **More info → Run anyway**.
The installer lets Sonbola through the Windows Firewall on your local network, so the tablet and phone can reach it.

**On the tablet and phone:** copy the APK to the device (USB cable, a memory card or a messaging app) and open it.
Android asks you to allow installing apps from that source; allow it, then tap **Install**.

## First start

Open Sonbola on the PC. It asks for the bakery's name and currency. Turn on **إضافة بيانات تجريبية** to load a week of
sample data so you can look around. When you're ready to start for real, remove it from
**الإعدادات → مسح البيانات التجريبية**. The bakery name and currency stay.

## Connect the tablet and the phone

1. On the PC, open **الإعدادات → الأجهزة → ربط جهاز**. A QR code and a 6-digit code appear. They're valid for 10
   minutes.
2. On the tablet or phone, open Sonbola and tap **مسح رمز الربط** to scan the QR code. If scanning doesn't work, type the
   PC's address and the 6-digit code shown on the PC instead.
3. Do the same for the other device.

The same screen on the PC lists every connected device and when it last synced. If a device is lost or replaced, remove
it there.

<img src="docs/screenshots/pairing-phone.png" alt="The pairing screen on the phone" width="30%">

> **Tip:** ask whoever set up your router to give the PC a fixed address. Otherwise the address can change and the
> devices may need to be connected again.

## Everyday use

**At the counter (tablet):** open a shift with the cash in the drawer (**فتح وردية**), tap products to sell them and
finish each sale with **إتمام البيع (نقداً)**. **إلغاء الفاتورة** cancels the last sale and puts its products back in
stock. At the end of the day, **إغلاق الوردية** asks for the cash you counted and shows the difference from what was
expected. The chip at the top shows **متصل** when the tablet can reach the PC. If it can't, keep selling: everything is
saved on the tablet and sent as soon as the connection returns.

**Manager (phone):** **اليوم** shows today's sales, the open shift and profit; **إدخال** records a daily sale, an
expense, production or a diesel reading; **المخزون** shows what's running low; **السجل** shows entries not yet
received by the PC. New entries work without a connection and are sent later. Changing or deleting something that's
already on the PC needs a connection.

**On the PC:** everything else: ingredients, recipes, purchases, production, staff and pay, expenses, diesel and reports.

## Keep the PC running

Closing the Sonbola window doesn't stop it. It keeps running next to the clock (the system tray) so the tablet and phone
can keep syncing. To really quit, use the tray icon. Sonbola starts with Windows, hidden in the tray. You can turn that
off in **الإعدادات → التشغيل**.

## Protect the management screens with a PIN

In **الإعدادات → رمز دخول الإدارة**, choose a 4–8 digit PIN. The PC asks for it whenever the window is opened, and the
manager phone uses the same PIN. When you turn it on, Sonbola shows a **recovery code once**. Write it down and keep it
somewhere safe: it is the only way to reset a forgotten PIN (**نسيت الرمز؟** on the PIN screen).

## Products sold by weight or volume

Each product has a unit: حبة (piece), كغ, غ, لتر, مل, عبوة (pack) or صينية (tray). Its price, stock, recipe yield and
production are all in that unit. Pieces, packs and trays are sold in whole numbers. Weights and volumes can be fractional,
for example 0.75 كغ at the tablet. Once a product has been produced, sold or had its stock adjusted, its unit can no longer
be changed.

Production can be entered in the product's own unit, in batches, or as kilograms of dough. Sonbola converts dough to the
product's unit using the recipe.

## Back up your data

In **الإعدادات → النسخ الاحتياطي**, **تصدير** saves all your data to one `.sonbola` file. Do this regularly and keep
copies off the PC, for example on a USB stick. **استيراد** restores from such a file. It replaces the current data,
and Sonbola keeps a copy of what it replaced first. The tablet and phone stay connected after a restore. If one of them
still had unsent sales or entries, it asks whether to send them into the restored data (**إرسال**) or drop them
(**حذفها**).

## Updating

Download the new version from the releases page and install it over the old one on **all three devices**: the PC, the
tablet and the phone. Your data and connections are kept. If a device is too old to work with the PC, it shows a red
message asking you to update it. The tablet keeps selling meanwhile and sends everything once it's updated.

## Troubleshooting

- **The tablet or phone shows غير متصل.** Check that it is on the same Wi-Fi as the PC and that Sonbola is running on
  the PC (look for the tray icon). If the PC's address changed, connect the device again.
- **The app looks broken on an older tablet.** Update **Android System WebView** on the tablet. If the device has no
  Play Store, install it from an APK.
- **Forgot the PIN.** Use **نسيت الرمز؟** with the recovery code.
- **A device warns that its clock is off.** Its date or time differs from the PC by more than 5 minutes. Fix it in the
  device's date and time settings so sales are recorded at the right time.

## For developers

Building, the project layout and releases are covered in [DEVELOPMENT.md](DEVELOPMENT.md).
