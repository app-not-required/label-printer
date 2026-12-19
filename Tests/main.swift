import Foundation

// Synthetic status with an independently calculated checksum.
var response = Data([0x64,0xff,1,8,0,0,0,3,0x10,9,3,25,80])
let checksum = response.reduce(UInt32(0x12345678 + 0x9b)) { $0 + UInt32($1) }
for shift in [0,8,16,24] { response.append(UInt8(truncatingIfNeeded: checksum >> shift)) }
response.append(0x9b)
var decoder = Decoder()
assert(decoder.receive(response.prefix(7)).isEmpty)
let status = Status(decoder.receive(response.dropFirst(7))[0])!
assert(status.bits == 0x1003 && status.battery == 80 && status.problems.isEmpty)
var bad = response
bad[6] ^= 1
assert(decoder.receive(bad + response + response).count == 2)
assert(Status(Packet(0xff, [0,0,3,8,9,3,25]))?.problems == ["out of paper"])
assert(Packet(16).encoded(sequence: 65) == [100,16,1,0,0,0,0,0,0,155])
let gap = Stock("22x14")!
let raster = gap.raster { x, y in (x == 143 && y == 0) || (x == 0 && y == 87) }
assert(raster.count == 144 * 12 && raster[0] == 4 && raster.last == 8)
let packets = gap.job(raster)
assert(packets.map(\.command) == [10,9,3,2,0,0,0,0,0,0,3])
assert(packets[2].payload == [2,32,3] && packets[3].payload == [9,0])
assert(packets.last!.payload == [1,32,3])
let tape = Stock("continuous")!
let job = tape.job(tape.raster { _, _ in false })
assert(job[2].payload == [0x12,32,0] && job.last!.payload == [8,0])
assert(job.filter { $0.command == 0 }.flatMap(\.payload).count == 240 * 12)
print("Status, framing, orientation and media tests passed.")

func inkCenter(_ raster: [UInt8]) -> Double {
    let count = raster.count / 12
    let columns = (0..<count).filter { row in
        raster[(12 * row)..<(12 * row + 12)].contains { $0 != 0 }
    }
    return Double(count - 1) - Double(columns.first! + columns.last!) / 2
}

let large = Stock("40x14")!
let center = inkCenter(try render("Mac test", on: large, preview: nil))
let adjusted = inkCenter(try render("Mac test", on: large, preview: nil, offsetMM: -2))
print("40x14 ink center", center, "of 280, shifted", adjusted)
assert(abs(center - 139.5) <= 3)
assert(abs(adjusted - center + 16) <= 3)
for size in ["22x14","30x14","30x15","40x12","40x14","50x14","continuous"] {
    let stock = Stock(size)!
    let image = try render("Zażółć", on: stock, preview: nil)
    assert(stock.job(image).filter { $0.command == 0 }.flatMap(\.payload) == image)
}
print("All layout tests passed.")
