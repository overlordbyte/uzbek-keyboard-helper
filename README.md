# O'zbek Keyboard Helper

Windows uchun yengil fon dasturi: odatdagidek `sh`, `ch`, `o'`, `g'` deb yozasiz, dastur esa ularni darhol yangi alifbo harflariga — `ş`, `ç`, `ö`, `ğ` — almashtirib beradi. Katta-kichik harf hisobga olinadi.

<p align="center">
  <a href="https://github.com/overlordbyte/uzbek-keyboard-helper/releases/latest/download/UzbekKeyboardHelper.exe">
    <img src="https://img.shields.io/github/v/release/overlordbyte/uzbek-keyboard-helper?label=%E2%AC%87%EF%B8%8F%20Yuklab%20olish&style=for-the-badge&color=0078D6" alt="Yuklab olish">
  </a>
  <a href="https://github.com/overlordbyte/uzbek-keyboard-helper/releases">
    <img src="https://img.shields.io/github/downloads/overlordbyte/uzbek-keyboard-helper/total?style=for-the-badge&color=28a745" alt="Jami yuklab olinganlar">
  </a>
</p>

---

## Qanday ishlaydi

| Yozasiz | Natija | Misol |
|---|---|---|
| `s` + `h` | `ş` | shahar → şahar |
| `c` + `h` | `ç` | choy → çoy |
| `o` + `'` | `ö` | o'zbek → özbek |
| `g` + `'` | `ğ` | tog' → toğ |

- **Katta harflar:** natijaning registri birinchi harfga qarab belgilanadi: `Sh` va `SH` → `Ş`, `sh` → `ş`.
- **Tutuq belgisi:** `'` dan tashqari `` ` ``, `’`, `‘`, `ʻ`, `ʼ` ham qabul qilinadi (US-International'dagi "dead key" ham).
- **Bekor qilish:** almashtirishdan keyin darhol `Backspace` bossangiz, yozganingiz qaytadi. Masalan, `shop` yozish uchun: `s` `h` `Backspace` `o` `p`.
- **Har bir qoidani alohida** yoqish yoki o'chirish mumkin.

## Xavfsizlik va chekka holatlar

Dastur faqat kursor qayerdaligini aniq bilganda almashtiradi. Quyidagi holatlarda kutilayotgan harf "unutiladi" va hech narsa o'zgarmaydi:

- sichqoncha bosilsa, oyna almashsa, `Tab`, `Enter`, `Esc`, strelkalar, `Home`/`End`, `Delete` va boshqa harf bo'lmagan tugmalar bosilsa;
- `Ctrl`, `Alt` yoki `Win` bilan yorliqlar ishlatilsa (masalan, `Ctrl+V`), `Ctrl+Backspace` ham shu jumladan;
- klaviatura tili kirill bo'lsa (`с`+`һ` kabi birikmalar tegilmaydi);
- IME (masalan, xitoy/yapon kiritish) ishlayotgan bo'lsa.

Almashtirish umuman qilinmaydigan joylar:

- **parol maydonlari** (klassik Windows parol oynalari);
- **boshqa dasturlar yuborgan tugmalar** — parol menejerlarining auto-type'i, masofaviy ish stoli, makroslar;
- **administrator huquqi bilan ishlayotgan dasturlar** (Windows ularga tugma yuborishga ruxsat bermaydi, shuning uchun harfingiz yo'qolmasligi uchun dastur ularga tegmaydi);
- siz **istisno ro'yxatiga** qo'shgan dasturlar (masalan, `code.exe`, `windowsterminal.exe`). Oynada "Oxirgi ochilgan dastur" tugmasi bilan bir bosishda qo'shish mumkin.

Ma'lum cheklov: brauzerlardagi parol maydonlarini Windows tashqi dasturga ko'rsatmaydi. Parol yozishdan oldin dasturni o'chirib qo'yish (tizim tepsisidagi bayroqni o'ng tugma bilan bosib, "Yoqilgan") yoki brauzerni istisnoga qo'shish mumkin.

## O'rnatish

1. Yuqoridagi **Yuklab olish** tugmasini bosing.
2. `UzbekKeyboardHelper.exe` faylini qulay joyga saqlang va ishga tushiring.
3. Birinchi ishga tushganda dastur Windows bilan birga ishga tushish uchun ro'yxatdan o'tadi (oynada o'chirib qo'yish mumkin).

Oynani yopsangiz, dastur tizim tepsisida (soat yonida, O'zbekiston bayrog'i) ishlashda davom etadi. Bayroqni bosish oynani ochadi, o'ng tugma esa menyuni ko'rsatadi.

## Talablar

- Windows 10 (1607+) yoki Windows 11, x64
- Hech qanday qo'shimcha runtime kerak emas — bitta `.exe` (~3.5 MB)

## Dasturchilar uchun

Dastur Rust'da yozilgan, interfeys [egui](https://github.com/emilk/egui) bilan.

```
src/
├── engine.rs      almashtirish mantig'i (platformaga bog'liq emas, to'liq testlangan)
├── rules.rs       qoidalar: sh→ş, ch→ç, o'→ö, g'→ğ
├── settings.rs    sozlamalar (%APPDATA%\UzbekKeyboardHelper\settings.json)
├── shared.rs      UI va hook oqimi o'rtasidagi umumiy holat
├── icon.rs        bayroq ikonkasi (koddan chiziladi, rasm fayllari yo'q)
├── ui.rs          egui oynasi
└── win/           Windows qismi: klaviatura/sichqoncha hook, tray, autostart
```

```sh
cargo test                 # mantiq testlari (istalgan OS'da)
cargo build --release      # Windows'da .exe
```

Avvalgi C# (.NET) versiyasi [`legacy-csharp`](https://github.com/overlordbyte/uzbek-keyboard-helper/tree/legacy-csharp) branch'ida va `v1.0.1` tag'ida saqlangan.

## Litsenziya

MIT
