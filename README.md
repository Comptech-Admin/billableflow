# BillableFlow

**Time tracking for drafters.** [Visit the website](https://comptech-admin.github.io/billableflow/)

BillableFlow is a Windows 11 program that keeps track of your drawing time and what it is worth. Start the timer, draw, and stop it. At the end of the month, you have a clear record of what to bill each client.

![The Time log: a list of work by date, client and project, with the timer on the right](docs/images/log.png)

*The names and amounts in these pictures are made up.*

## What it does

- **Times your work** by client and project. It keeps the right time even if the window is minimized.
- **Reminds you to start the timer.** If you draw for about two minutes with the timer off, a small window asks whether to start it. It knows DraftSight, AutoCAD, Revit, SketchUp and other common CAD programs.
- **Shows a small timer** that stays on top of your drawing, or lets other windows cover it. *(New in 1.2)*
- **Tracks revisions,** including who asked for the change, so you can show a client what each round cost.
- **Charges your way:** by the hour, with different rates for projects and kinds of work, or a flat price. *(Flat prices are new in 1.2)*
- **Points out work with no charge,** so nothing is given away by accident. *(New in 1.2)*
- **Makes reports** you can print, save as a PDF or open in Excel.
- **Backs up your records by itself,** with a second copy in another folder, such as Google Drive.

| The reminder | The small timer |
|---|---|
| ![A window saying the timer is off, with buttons to start it](docs/images/reminder.png) | ![A small clock with the project and a Start button](docs/images/small.png) |

## Install it

You need a Windows 11 PC and the setup file, named like `BillableFlow-Setup-1.3.0.exe`. The setup file is not on this page. Ask the person who shared BillableFlow with you for the latest one.

1. If the file came as a .zip, right-click it and choose **Extract All**.
2. Double-click the setup file.
3. Windows may warn you, because the program is not signed. If you trust where the file came from, choose **More info**, then **Run anyway**.
4. Open BillableFlow from the shortcut on your desktop.

## Start using it

1. Open **Projects** and add a project, with the client and your usual rate.
2. On the right, choose the project and type what you are working on.
3. Choose **Start**. When you finish, choose **Stop and save**.

The **Help** tab in the program explains everything else, step by step.

## Update it

BillableFlow looks for new versions by itself. *(New in 1.3)* When there is one, choose **Install the update** on the right side of the window.

If the PC is not online, open **Settings**, choose **Install an update file** and pick the new setup file.

Your records stay in place and are backed up first.

## Your records are private

Your time records stay on your PC and in the backup folders you choose. They are never stored on this GitHub page.

---

*Working on the code? See the [developer notes](docs/development.md).*
