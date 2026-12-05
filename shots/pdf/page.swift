import PDFKit
import AppKit
let doc = PDFDocument(url: URL(fileURLWithPath: CommandLine.arguments[1]))!
let i = Int(CommandLine.arguments[2])!
let page = doc.page(at: i)!
let img = page.thumbnail(of: NSSize(width: 700, height: 990), for: .mediaBox)
let rep = NSBitmapImageRep(data: img.tiffRepresentation!)!
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: CommandLine.arguments[3]))
print(doc.pageCount)
