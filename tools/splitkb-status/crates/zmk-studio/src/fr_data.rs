// Reverse mapping data for the French (AZERTY) layout, extracted from the
// `keys_fr.h` header (ZMK locale headers generated from Unicode CLDR data).
// The original header carries the following notice, reproduced as required:
//
//
// Localized Keys for French
//
// This file was generated from data with the following license:
//
// UNICODE, INC. LICENSE AGREEMENT - DATA FILES AND SOFTWARE
//
// See Terms of Use for definitions of Unicode Inc.'s
// Data Files and Software.
//
// NOTICE TO USER: Carefully read the following legal agreement.
// BY DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING UNICODE INC.'S
// DATA FILES ("DATA FILES"), AND/OR SOFTWARE ("SOFTWARE"),
// YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
// TERMS AND CONDITIONS OF THIS AGREEMENT.
// IF YOU DO NOT AGREE, DO NOT DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE
// THE DATA FILES OR SOFTWARE.
//
// COPYRIGHT AND PERMISSION NOTICE
//
// Copyright © 1991-2022 Unicode, Inc. All rights reserved.
// Distributed under the Terms of Use in https://www.unicode.org/copyright.html.
//
// Permission is hereby granted, free of charge, to any person obtaining
// a copy of the Unicode data files and any associated documentation
// (the "Data Files") or Unicode software and any associated documentation
// (the "Software") to deal in the Data Files or Software
// without restriction, including without limitation the rights to use,
// copy, modify, merge, publish, distribute, and/or sell copies of
// the Data Files or Software, and to permit persons to whom the Data Files
// or Software are furnished to do so, provided that either
// (a) this copyright and permission notice appear with all copies
// of the Data Files or Software, or
// (b) this copyright and permission notice appear in associated
// Documentation.
//
// THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF
// ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
// WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
// NONINFRINGEMENT OF THIRD PARTY RIGHTS.
// IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS
// NOTICE BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL
// DAMAGES, OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE,
// DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER
// TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR
// PERFORMANCE OF THE DATA FILES OR SOFTWARE.
//
// Except as contained in this notice, the name of a copyright holder
// shall not be used in advertising or otherwise to promote the sale,
// use or other dealings in these Data Files or Software without prior
// written authorization of the copyright holder.
//

/// `(character, implicit modifiers, keyboard-page usage id, header name)`.
pub(crate) const FR_KEYS: &[(&str, u8, u16, &str)] = &[
    ("!", 0x00, 0x38, "FR_EXCLAMATION"),
    ("\"", 0x00, 0x20, "FR_DOUBLE_QUOTES"),
    ("#", 0x40, 0x20, "FR_HASH"),
    ("$", 0x00, 0x30, "FR_DOLLAR"),
    ("%", 0x02, 0x34, "FR_PERCENT"),
    ("&", 0x00, 0x1E, "FR_AMPERSAND"),
    ("'", 0x00, 0x21, "FR_SINGLE_QUOTE"),
    ("(", 0x00, 0x22, "FR_LEFT_PARENTHESIS"),
    (")", 0x00, 0x2D, "FR_RIGHT_PARENTHESIS"),
    ("*", 0x00, 0x31, "FR_ASTERISK"),
    ("+", 0x02, 0x2E, "FR_PLUS"),
    (",", 0x00, 0x10, "FR_COMMA"),
    ("-", 0x00, 0x23, "FR_MINUS"),
    (".", 0x02, 0x36, "FR_PERIOD"),
    ("/", 0x02, 0x37, "FR_SLASH"),
    ("0", 0x02, 0x27, "FR_N0"),
    ("1", 0x02, 0x1E, "FR_N1"),
    ("2", 0x02, 0x1F, "FR_N2"),
    ("3", 0x02, 0x20, "FR_N3"),
    ("4", 0x02, 0x21, "FR_N4"),
    ("5", 0x02, 0x22, "FR_N5"),
    ("6", 0x02, 0x23, "FR_N6"),
    ("7", 0x02, 0x24, "FR_N7"),
    ("8", 0x02, 0x25, "FR_N8"),
    ("9", 0x02, 0x26, "FR_N9"),
    (":", 0x00, 0x37, "FR_COLON"),
    (";", 0x00, 0x36, "FR_SEMICOLON"),
    ("<", 0x00, 0x64, "FR_LESS_THAN"),
    ("=", 0x00, 0x2E, "FR_EQUAL"),
    (">", 0x02, 0x64, "FR_GREATER_THAN"),
    ("?", 0x02, 0x10, "FR_QUESTION"),
    ("@", 0x40, 0x27, "FR_AT_SIGN"),
    ("[", 0x40, 0x22, "FR_LEFT_BRACKET"),
    ("\\", 0x40, 0x25, "FR_BACKSLASH"),
    ("]", 0x40, 0x2D, "FR_RIGHT_BRACKET"),
    ("^", 0x00, 0x2F, "FR_CARET"),
    ("_", 0x00, 0x25, "FR_UNDERSCORE"),
    ("`", 0x40, 0x24, "FR_GRAVE"),
    ("a", 0x00, 0x14, "FR_A"),
    ("b", 0x00, 0x05, "FR_B"),
    ("c", 0x00, 0x06, "FR_C"),
    ("d", 0x00, 0x07, "FR_D"),
    ("e", 0x00, 0x08, "FR_E"),
    ("f", 0x00, 0x09, "FR_F"),
    ("g", 0x00, 0x0A, "FR_G"),
    ("h", 0x00, 0x0B, "FR_H"),
    ("i", 0x00, 0x0C, "FR_I"),
    ("j", 0x00, 0x0D, "FR_J"),
    ("k", 0x00, 0x0E, "FR_K"),
    ("l", 0x00, 0x0F, "FR_L"),
    ("m", 0x00, 0x33, "FR_M"),
    ("n", 0x00, 0x11, "FR_N"),
    ("o", 0x00, 0x12, "FR_O"),
    ("p", 0x00, 0x13, "FR_P"),
    ("q", 0x00, 0x04, "FR_Q"),
    ("r", 0x00, 0x15, "FR_R"),
    ("s", 0x00, 0x16, "FR_S"),
    ("t", 0x00, 0x17, "FR_T"),
    ("u", 0x00, 0x18, "FR_U"),
    ("v", 0x00, 0x19, "FR_V"),
    ("w", 0x00, 0x1D, "FR_W"),
    ("x", 0x00, 0x1B, "FR_X"),
    ("y", 0x00, 0x1C, "FR_Y"),
    ("z", 0x00, 0x1A, "FR_Z"),
    ("{", 0x40, 0x21, "FR_LEFT_BRACE"),
    ("|", 0x40, 0x23, "FR_PIPE"),
    ("}", 0x40, 0x2E, "FR_RIGHT_BRACE"),
    ("~", 0x40, 0x1F, "FR_TILDE"),
    ("£", 0x02, 0x30, "FR_POUND_SIGN"),
    ("¤", 0x40, 0x30, "FR_CURRENCY_SIGN"),
    ("§", 0x02, 0x38, "FR_SECTION"),
    ("¨", 0x02, 0x2F, "FR_UMLAUT"),
    ("°", 0x02, 0x2D, "FR_DEGREE"),
    ("²", 0x00, 0x35, "FR_SUPER2"),
    ("µ", 0x02, 0x31, "FR_MU"),
    ("à", 0x00, 0x27, "FR_A_GRAVE"),
    ("ç", 0x00, 0x26, "FR_C_CEDILLA"),
    ("è", 0x00, 0x24, "FR_E_GRAVE"),
    ("é", 0x00, 0x1F, "FR_E_ACUTE"),
    ("ù", 0x00, 0x34, "FR_U_GRAVE"),
    ("€", 0x40, 0x08, "FR_EURO"),
];
