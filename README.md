# Tail

> Still being tested. Don't put anything on it yet that you can't afford to lose.

Orchard and Ubuntu on a USB drive that remembers. Start any PC from it and pick up where you left off: same apps, same files, same sign-ins. When you want to try something risky, start a **Clean Session** instead, which forgets everything at shutdown.

It's the sibling of [Disposable OS](https://github.com/s-rakim/disposable-os), which only does the forgetting part.

- **Saved, and encrypted.** Orchard and Ubuntu each keep their own area on the drive, locked with your password.
- **A Clean Session can't reach any of it.** It never has your password, and writing to the drive is blocked.
- **Shared storage** opens in both systems, and in Windows.
- **The PC's own drives stay locked.** You can read files on them, but not change them.

## Before you start

- You need a USB drive of **32 GB or more**. An SSD feels close to a normal PC. A spinning hard drive works, but starts slowly.
- **Everything on the drive will be erased**, every partition of it.
- To build the image you need Ubuntu 24.04 or newer, [Rust](https://rustup.rs) and about 25 GB of free disk. WSL on Windows works.

## 1. Build the image

```bash
git clone https://github.com/s-rakim/tail
```

```bash
cd tail
```

```bash
sudo --preserve-env=PATH python3 live/build.py
```

It downloads Canonical's Ubuntu, checks it, adds every update and Orchard, and writes `dist/tail.iso`. If your connection drops, it carries on from where it stopped.

## 2. Put it on the drive

1. Download [Rufus](https://rufus.ie) on Windows and open it.
2. Under **Device**, pick your drive. If it's a hard drive or SSD and isn't listed, open **Show advanced drive properties** and tick **List USB Hard Drives**. Check the name and size twice.
3. Next to **Boot selection**, click **Select** and choose `tail.iso`.
4. Click **Start**, choose **Write in DD Image mode**, and click **OK**.
5. When the bar says **Ready**, close Rufus. If Windows asks to format the drive, click **Cancel**.

## 3. Set it up

1. Restart the PC with the drive plugged in, and open its boot menu: usually **F12**, **F9** on HP, **F8** on Asus, or **Esc**.
2. Pick the USB drive, then choose **Orchard**.
3. The first time, a **Set Up This Disk** window opens. Choose a password.
4. **Write down the recovery key.** It's shown once, and it's the only way in if you forget the password.
5. Click **Restart and Start Saving**.

From then on, Orchard and Ubuntu ask for your password as they start, and keep everything.

## The menu

| Choice | What it does |
| --- | --- |
| **Orchard**, **Ubuntu** | Start with everything as you left it |
| **Clean Session** | Starts either one fresh, in memory. Everything's gone at shutdown |
| **More** | Reset one system, change your password, or start with safe graphics |

In a Clean Session, the password is `sandbox`.

**Always shut down before you unplug the drive.** If it does get pulled out, the next start repairs what it can, but you may lose whatever was being saved.

## What goes where

| Area | On a 1 TB drive | Encrypted |
| --- | --- | --- |
| The system | 8 GB | No, and it never changes |
| Orchard | 250 GB | Yes |
| Ubuntu | 150 GB | Yes |
| Shared | About 590 GB | **No**, so Windows can open it |

Smaller drives are split in the same spirit. In a Clean Session, Shared can be read but not changed.

## Newer versions

Build the image again and put it on the same drive with Rufus. On the next start, choose **Keep My Data**. Your files, settings and Wi-Fi networks carry over. Apps installed from a `.deb` or App Center need installing again, because they were made to fit the version underneath.

Back up first. Writing an image is always a risk to what's on a drive.

## How far the protection goes

- Whatever you run in a session that's saved **can stay there**, bad things included. Use a Clean Session for anything you don't trust.
- The encryption protects a lost or stolen drive. It doesn't help while the system is running and unlocked.
- The start-up files and the system aren't encrypted. Someone who has the drive for a while could tamper with them to catch your password the next time.
- Forget the password and lose the recovery key, and the data is gone. Nobody can bring it back.
- The locks stop ordinary writes from any program, administrators included. They aren't built to hold off malware made to attack the system from inside.
- Ubuntu's updates install by themselves in a saved session. The kernel stays at the version in the image, so build a new one every month or two.
- USB drives fail and get lost. Keep a copy of anything that matters.

## Try it without a drive

```bash
python3 live/try.py orchard --disk pretend.qcow2
```

It starts in a virtual PC and remembers between runs, as long as you give it the same `--disk`.

## What's where

| Folder | What's in it |
| --- | --- |
| `live` | Everything that makes the drive: build script, menu, encryption, locks |
| `live/shared/usr/lib/tail`, `live/shared/usr/bin/tail-setup` | Setting up, resetting, and changing the password |
| `live/boot/initrd` | What runs before either system starts |
| `ui`, `src-tauri`, `core` | Orchard itself |

The image contains Ubuntu, which belongs to Canonical. Keep it for yourself: their [terms](https://canonical.com/legal/intellectual-property-policy) don't allow sharing a changed version under the Ubuntu name without asking them.
