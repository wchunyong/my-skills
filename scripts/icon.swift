import AppKit
let dir = URL(fileURLWithPath: CommandLine.arguments[1])
for size in [16, 32, 128, 256, 512] {
    for density in [1, 2] {
        let n = size * density
        let rep = NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:n,pixelsHigh:n,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep:rep)
        let ctx = NSGraphicsContext.current!.cgContext
        ctx.scaleBy(x:CGFloat(n)/1024, y:CGFloat(n)/1024)
        NSColor(srgbRed:0.10,green:0.14,blue:0.22,alpha:1).setFill()
        NSBezierPath(roundedRect:NSRect(x:75,y:75,width:874,height:874),xRadius:200,yRadius:200).fill()
        for (offset,color) in [(0,0x537bcc),(151,0x70aaef),(302,0xa5d8fe)] {
            let z = CGFloat(offset)
            let path = NSBezierPath()
            path.move(to:NSPoint(x:237,y:369+z))
            for p in [(512,493),(787,369),(512,245)] {path.line(to:NSPoint(x:CGFloat(p.0),y:CGFloat(p.1)+z))}
            path.close()
            let c=NSColor(srgbRed:CGFloat(color>>16)/255,green:CGFloat((color>>8)&255)/255,blue:CGFloat(color&255)/255,alpha:1)
            c.setFill();c.setStroke()
            path.lineJoinStyle = .round
            path.lineWidth = 48
            path.fill();path.stroke()
        }
        NSGraphicsContext.current = nil
        let file = "icon_\(size)x\(size)" + (density==2 ? "@2x" : "") + ".png"
        try rep.representation(using:.png,properties:[:])!.write(to:dir.appendingPathComponent(file))
    }
}
