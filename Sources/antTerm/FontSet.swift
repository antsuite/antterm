import AppKit
import CoreText
import Metal
import TerminalCore

struct Glyph {
    var x: Float = 0, y: Float = 0, w: Float = 0, h: Float = 0 // rectángulo en el atlas
    var isColor = false
    var isEmpty: Bool { w == 0 }
}

/// Fuente a un tamaño concreto con su atlas de glifos. Se comparte entre paneles. Solo hilo principal.
final class FontSet {
    let cellW: Int, cellH: Int, pad: Int
    let underlineY: Int, strikeY: Int, line: Int
    private let baseline: Int // desde abajo
    private let fonts: [CTFont]
    private let device: MTLDevice
    private(set) var texture: MTLTexture
    /// Cambia cuando el atlas se vacía: las coordenadas anteriores dejan de valer.
    private(set) var generation = 0
    private var cache: [UInt64: Glyph] = [:]
    private var ascii = [Glyph?](repeating: nil, count: 128 * 4)
    private var penX = 0, penY = 0
    private static let size = 2048

    private struct Key: Hashable { let family: String; let size: Double; let scale: CGFloat; let adjust: Double }
    private static var shared: [Key: FontSet] = [:]
    static func get(family: String, size: Double, scale: CGFloat, adjust: Double, device: MTLDevice) -> FontSet {
        let k = Key(family: family, size: size, scale: scale, adjust: adjust)
        if let f = shared[k] { return f }
        if shared.count > 8 { shared.removeAll() } // las vistas conservan la suya
        let f = FontSet(family: family, px: size * scale, adjust: Int((adjust * scale).rounded()), device: device)
        shared[k] = f
        return f
    }

    static func exists(_ family: String) -> Bool {
        let f = CTFontCreateWithName(family as CFString, 12, nil)
        let names = [CTFontCopyFamilyName(f), CTFontCopyPostScriptName(f), CTFontCopyFullName(f)].map { ($0 as String).lowercased() }
        return names.contains(family.lowercased())
    }

    /// La fuente con ese nombre: una familia, una fuente concreta o una familia con su peso («Fira Code Light»). nil si no está.
    static func resolve(_ name: String, _ px: CGFloat) -> CTFont? {
        if exists(name) { return CTFontCreateWithName(name as CFString, px, nil) }
        guard let (family, weight) = fontWeight(name), exists(family) else { return nil }
        func plain(_ s: String) -> String { s.lowercased().filter { $0 != " " && $0 != "-" } }
        let style = plain(String(name.trimmingCharacters(in: .whitespaces).dropFirst(family.count)))
        let members = NSFontManager.shared.availableMembers(ofFontFamily: CTFontCopyFamilyName(CTFontCreateWithName(family as CFString, 12, nil)) as String) ?? []
        if let ps = members.first(where: { ($0[1] as? String).map(plain) == style })?[0] as? String { return CTFontCreateWithName(ps as CFString, px, nil) }
        // Sin ese peso exacto, el más parecido.
        let trait = [100: -0.8, 200: -0.6, 300: -0.4, 400: 0, 450: 0.1, 500: 0.23, 600: 0.3, 700: 0.4, 800: 0.56, 900: 0.62][weight] ?? 0
        let d = CTFontDescriptorCreateWithAttributes([kCTFontFamilyNameAttribute: family, kCTFontTraitsAttribute: [kCTFontWeightTrait: trait]] as CFDictionary)
        return CTFontCreateWithFontDescriptor(d, px, nil)
    }

    /// Los iconos de uso privado no tienen reserva en el sistema: se buscan en las Nerd Font instaladas.
    static func isIcon(_ cp: UInt32) -> Bool { (0xE000...0xF8FE).contains(cp) || (0xF0000...0x10FFFD).contains(cp) } // U+F8FF es la manzana
    private static let nerdFonts: [String] = {
        func rank(_ n: String) -> Int { n == "Symbols Nerd Font Mono" ? 0 : n.hasPrefix("Symbols") ? 1 : n.hasSuffix("Mono") ? 2 : 3 }
        return NSFontManager.shared.availableFontFamilies.filter { $0.contains("Nerd Font") }.sorted { (rank($0), $0) < (rank($1), $1) }
    }()
    private static func has(_ f: CTFont, _ text: String) -> Bool {
        let u = Array(text.utf16); var g = [CGGlyph](repeating: 0, count: u.count)
        return CTFontGetGlyphsForCharacters(f, u, &g, u.count)
    }
    /// La fuente que dibuja ese carácter, antes de las reservas del sistema.
    private func font(_ cp: UInt32, _ style: Int, _ text: String) -> CTFont {
        let own = fonts[style]
        guard Self.isIcon(cp), !Self.has(own, text) else { return own }
        return Self.nerdFonts.lazy.map { CTFontCreateWithName($0 as CFString, CTFontGetSize(own), nil) }.first { Self.has($0, text) } ?? own
    }
    /// Para las pruebas: si sale el cuadro de «no hay símbolo».
    func isMissing(_ cp: UInt32) -> Bool {
        let s = String(UnicodeScalar(cp)!) as CFString, f = CTFontCreateForString(font(cp, 0, s as String), s, CFRange(location: 0, length: CFStringGetLength(s)))
        return !BoxDrawing.handles(cp) && CTFontCopyPostScriptName(f) as String == "LastResort"
    }

    private init(family: String, px: CGFloat, adjust: Int, device: MTLDevice) {
        self.device = device
        let base = FontSet.resolve(family, px) ?? NSFont.monospacedSystemFont(ofSize: px, weight: .regular) as CTFont
        func trait(_ t: CTFontSymbolicTraits) -> CTFont { CTFontCreateCopyWithSymbolicTraits(base, px, nil, t, t) ?? base }
        fonts = [base, trait(.traitBold), trait(.traitItalic), trait([.traitBold, .traitItalic])]
        var ch: UniChar = 0x4D, g: CGGlyph = 0, adv = CGSize.zero
        CTFontGetGlyphsForCharacters(base, &ch, &g, 1)
        CTFontGetAdvancesForGlyphs(base, .horizontal, &g, &adv, 1)
        cellW = max(2, Int(adv.width.rounded()))
        let ascent = CTFontGetAscent(base), descent = CTFontGetDescent(base), leading = CTFontGetLeading(base)
        let natural = Int((ascent + descent + leading).rounded())
        cellH = max(4, natural + adjust)
        baseline = Int((descent + leading / 2).rounded()) + adjust / 2
        line = max(1, Int(CTFontGetUnderlineThickness(base).rounded()))
        pad = max(2, cellW / 3)
        underlineY = min(cellH - line, cellH - baseline + max(1, line))
        strikeY = cellH - baseline - Int(CTFontGetXHeight(base) / 2) - line / 2
        texture = FontSet.makeTexture(device)
    }
    private static func makeTexture(_ d: MTLDevice) -> MTLTexture {
        let desc = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba8Unorm, width: size, height: size, mipmapped: false)
        desc.usage = .shaderRead
        return d.makeTexture(descriptor: desc)!
    }

    /// style: bit 0 negrita, bit 1 cursiva.
    func glyph(_ cp: UInt32, style: Int, wide: Bool, text: () -> String) -> Glyph {
        if cp < 128 && !wide {
            let i = Int(cp) * 4 + style
            if let g = ascii[i] { return g }
            let g = rasterize(cp, style, 1, text()); ascii[i] = g
            return g
        }
        let key = UInt64(cp) | UInt64(style) << 32 | (wide ? 1 << 34 : 0)
        if let g = cache[key] { return g }
        let g = rasterize(cp, style, wide ? 2 : 1, text())
        cache[key] = g
        return g
    }

    private func rasterize(_ cp: UInt32, _ style: Int, _ span: Int, _ text: String) -> Glyph {
        let w = cellW * span + 2 * pad, h = cellH + 2 * pad
        if penX + w > Self.size { penX = 0; penY += h }
        if penY + h > Self.size {
            texture = Self.makeTexture(device); generation += 1
            cache.removeAll(); ascii = .init(repeating: nil, count: 128 * 4); penX = 0; penY = 0
        }
        let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.setShouldSmoothFonts(false)
        ctx.translateBy(x: CGFloat(pad), y: CGFloat(pad))
        var isColor = false
        if BoxDrawing.handles(cp) {
            BoxDrawing.draw(cp, in: ctx, w: cellW * span, h: cellH, light: line)
        } else {
            let attrs = [kCTFontAttributeName: font(cp, style, text), kCTForegroundColorFromContextAttributeName: true] as [CFString: Any]
            let line = CTLineCreateWithAttributedString(CFAttributedStringCreate(nil, text as CFString, attrs as CFDictionary)!)
            for run in CTLineGetGlyphRuns(line) as! [CTRun] {
                let a = CTRunGetAttributes(run) as! [CFString: Any]
                if let f = a[kCTFontAttributeName], CTFontGetSymbolicTraits(f as! CTFont).contains(.traitColorGlyphs) { isColor = true }
            }
            var asc: CGFloat = 0, desc: CGFloat = 0
            let width = CTLineGetTypographicBounds(line, &asc, &desc, nil)
            let room = CGFloat(cellW * span)
            // Los glifos de reserva más grandes que su celda se reducen y centran.
            var s = width > room + 1 ? room / width : 1
            if isColor { s = min(s, CGFloat(cellH) / (asc + desc)) }
            let foreign = isColor || s < 1 || span == 2
            let x = foreign ? (room - width * s) / 2 : 0
            let y = isColor ? (CGFloat(cellH) - (asc + desc) * s) / 2 + desc * s : CGFloat(baseline)
            ctx.setFillColor(gray: 1, alpha: 1)
            // Los iconos se salen de lo que dicen medir: se ajustan por su tinta.
            let ink = Self.isIcon(cp) ? CTLineGetBoundsWithOptions(line, .useGlyphPathBounds) : .null
            if !ink.isNull, ink.width > 0, ink.minX < -1 || ink.maxX > room + 1 || ink.height > CGFloat(cellH) {
                s = min(1, room / ink.width, CGFloat(cellH) / ink.height)
                ctx.translateBy(x: (room - ink.width * s) / 2 - ink.minX * s, y: (CGFloat(cellH) - ink.height * s) / 2 - ink.minY * s)
            } else { ctx.translateBy(x: x, y: y) }
            ctx.scaleBy(x: s, y: s)
            ctx.textPosition = .zero
            CTLineDraw(line, ctx)
        }
        texture.replace(region: MTLRegionMake2D(penX, penY, w, h), mipmapLevel: 0, withBytes: ctx.data!, bytesPerRow: w * 4)
        defer { penX += w }
        return Glyph(x: Float(penX), y: Float(penY), w: Float(w), h: Float(h), isColor: isColor)
    }
}
