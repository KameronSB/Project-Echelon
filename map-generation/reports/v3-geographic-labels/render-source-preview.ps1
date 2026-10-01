param(
    [string]$Svg = "map-generation/reports/v3-geographic-labels/raw-source-preview.svg",
    [string]$Png = "map-generation/reports/v3-geographic-labels/raw-source-preview.png"
)
$ErrorActionPreference = "Stop"
# Offline static rendering of this report's restricted SVG vocabulary. No UI,
# network access or package installation. Geometry and SVG paint order are kept.
Add-Type -ReferencedAssemblies System.Drawing,System.Xml,System.Xml.Linq,System.Core -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;
using System.Xml.Linq;

public static class EchelonReportSvg {
    static string A(XElement e, string key, string fallback) {
        XAttribute a = e.Attribute(key); return a == null ? fallback : a.Value;
    }
    static float Number(string value) { return float.Parse(value, CultureInfo.InvariantCulture); }
    static float N(XElement e, string key, string fallback) { return Number(A(e, key, fallback)); }
    static Color C(string value) { return ColorTranslator.FromHtml(value); }
    static PointF P(float x, float y) { return new PointF(x, y); }
    static void Paint(Graphics g, XElement e, GraphicsPath path) {
        string fill = A(e, "fill", "black"), stroke = A(e, "stroke", "none");
        if (fill != "none") using (Brush brush = new SolidBrush(C(fill))) g.FillPath(brush, path);
        if (stroke != "none") using (Pen pen = new Pen(C(stroke), N(e, "stroke-width", "1"))) g.DrawPath(pen, path);
    }
    static GraphicsPath ParsePath(string data) {
        GraphicsPath path = new GraphicsPath(FillMode.Alternate);
        MatchCollection tokens = Regex.Matches(data, @"[MLZmlz]|[-+]?(?:\d*\.\d+|\d+\.?\d*)(?:[eE][-+]?\d+)?");
        char command = ' ';
        PointF previous = new PointF();
        for (int i = 0; i < tokens.Count;) {
            string token = tokens[i].Value;
            if (Regex.IsMatch(token, @"^[MLZmlz]$")) {
                command = token[0]; i++;
                if (command == 'Z' || command == 'z') { path.CloseFigure(); continue; }
            }
            if (command != 'M' && command != 'L') throw new Exception("Unsupported SVG path command " + command);
            if (i + 1 >= tokens.Count) throw new Exception("Incomplete SVG path point");
            PointF next = P(Number(tokens[i++].Value), Number(tokens[i++].Value));
            if (command == 'M') { path.StartFigure(); command = 'L'; }
            else path.AddLine(previous, next);
            previous = next;
        }
        return path;
    }
    public static void Render(string source, string destination) {
        XElement root = XDocument.Load(source).Root;
        int width = (int)N(root, "width", "1400"), height = (int)N(root, "height", "1100");
        var counts = new SortedDictionary<string, int>();
        using (Bitmap bitmap = new Bitmap(width, height)) using (Graphics g = Graphics.FromImage(bitmap)) {
            g.Clear(Color.White);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
            foreach (XElement e in root.Elements()) {
                string tag = e.Name.LocalName;
                counts[tag] = counts.ContainsKey(tag) ? counts[tag] + 1 : 1;
                using (GraphicsPath path = new GraphicsPath(FillMode.Alternate)) {
                    if (tag == "polygon") {
                        string[] pairs = Regex.Split(A(e, "points", "").Trim(), @"\s+");
                        PointF[] points = pairs.Select(pair => pair.Split(',')).Select(v => P(Number(v[0]), Number(v[1]))).ToArray();
                        path.AddPolygon(points); Paint(g, e, path);
                    } else if (tag == "rect") {
                        string w = A(e, "width", "0"), h = A(e, "height", "0");
                        path.AddRectangle(new RectangleF(N(e, "x", "0"), N(e, "y", "0"), w == "100%" ? width : Number(w), h == "100%" ? height : Number(h)));
                        Paint(g, e, path);
                    } else if (tag == "circle") {
                        float r = N(e, "r", "0");
                        path.AddEllipse(N(e, "cx", "0") - r, N(e, "cy", "0") - r, 2 * r, 2 * r);
                        Paint(g, e, path);
                    } else if (tag == "line") {
                        path.AddLine(N(e, "x1", "0"), N(e, "y1", "0"), N(e, "x2", "0"), N(e, "y2", "0"));
                        Paint(g, e, path);
                    } else if (tag == "path") {
                        using (GraphicsPath parsed = ParsePath(A(e, "d", ""))) Paint(g, e, parsed);
                    } else if (tag == "text") {
                        FontStyle style = A(e, "font-style", "normal") == "italic" ? FontStyle.Italic : FontStyle.Regular;
                        if (A(e, "font-weight", "400") == "600" || A(e, "font-weight", "400") == "bold") style |= FontStyle.Bold;
                        using (Font font = new Font("Arial", N(e, "font-size", "16"), style, GraphicsUnit.Pixel))
                        using (Brush brush = new SolidBrush(C(A(e, "fill", "black")))) {
                            float baseline = font.Size * font.FontFamily.GetCellAscent(style) / font.FontFamily.GetEmHeight(style);
                            g.DrawString(e.Value, font, brush, N(e, "x", "0"), N(e, "y", "0") - baseline, StringFormat.GenericTypographic);
                        }
                    } else throw new Exception("Unsupported SVG element " + tag);
                }
            }
            bitmap.Save(destination, ImageFormat.Png);
        }
        Console.WriteLine("Rendered " + width + "x" + height + " to " + destination);
        foreach (var entry in counts) Console.WriteLine(entry.Key + ": " + entry.Value);
    }
}
'@
[EchelonReportSvg]::Render((Join-Path (Get-Location) $Svg), (Join-Path (Get-Location) $Png))
