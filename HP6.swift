import Foundation

// HP6-C packet layout and media settings from TiMini Print's XEasyLabel profile.
// See README for the reference revision and hardware verification notes.
struct Stock {
    let length: Int   // pixels along the feed direction
    let height: Int   // printable dots across the head
    let inset: Int
    let gap: Bool

    init?(_ name: String) {
        height = name == "40x12" ? 80 : 88
        inset = height == 80 ? 9 : 5
        if ["t20","t30","t40","t50","t60","t80","t100"].contains(name),
           let mm = Int(name.dropFirst()) {
            length = mm * 8
            gap = false
            return
        }
        gap = name != "continuous"
        switch name {
        case "continuous": length = 240
        case "22x14": length = 144
        case "30x14", "30x15": length = 208
        case "40x14", "40x12": length = 280
        case "50x14": length = 360
        default: return nil
        }
    }

    // The head is 96 dots. Rotate the landscape preview 270 degrees clockwise,
    // with the rightmost column entering the printer first, MSB first.
    func raster(isBlack: (Int, Int) -> Bool) -> [UInt8] {
        var bytes = [UInt8](repeating: 0, count: length * 12)
        for row in 0..<length {
            for y in 0..<height where isBlack(length - row - 1, y) {
                let dot = y + inset
                bytes[row * 12 + dot / 8] |= 0x80 >> (dot % 8)
            }
        }
        return bytes
    }

    func job(_ raster: [UInt8]) -> [Packet] {
        precondition(raster.count == length * 12)
        var commands = [Packet(10, [25]), Packet(9, [9])]
        if gap {
            let margin = length < 240 ? 16 : 20
            let advance = Int(Double(margin - 4) - 0.015 * Double(length))
            commands += [Packet(3, [2, 32, 3]), Packet(2, [UInt8(advance), 0])]
        } else {
            commands.append(Packet(3, [0x12, 32, 0]))
        }
        for start in stride(from: 0, to: raster.count, by: 288) {
            commands.append(Packet(0, Array(raster[start..<min(start + 288, raster.count)])))
        }
        commands += gap ? [Packet(3, [1, 32, 3])] : [Packet(3, [0x11, 32, 0]), Packet(2, [8, 0])]
        return commands
    }
}

struct Packet {
    let command: UInt8
    let payload: [UInt8]

    init(_ command: UInt8, _ payload: [UInt8] = []) {
        self.command = command
        self.payload = payload
    }

    func encoded(sequence: Int) -> [UInt8] {
        let header: [UInt8] = [0x64, command, UInt8(sequence % 64),
                               UInt8(payload.count & 255), UInt8(payload.count >> 8)]
        return header + payload + [0, 0, 0, 0, 0x9b]
    }
}

struct Status {
    let bits: Int
    let battery: UInt8?
    let printing: Bool
    var problems: [String] {
        let flags = ["cover open", "low battery", "overheating", "out of paper"]
        var issues = flags.indices.filter { bits & (256 << $0) != 0 }.map { flags[$0] }
        if bits & 1 == 0 { issues.append("cutter unavailable") }
        return issues
    }

    init?(_ packet: Packet) {
        let bytes = packet.payload
        guard (packet.command == 0xff && [7, 8, 12].contains(bytes.count)) ||
              ([0x80, 0x81].contains(packet.command) && bytes.count == 8) else { return nil }
        bits = Int(bytes[2]) + Int(bytes[3]) * 256
        battery = bytes.count > 7 && bytes[7] <= 100 ? bytes[7] : nil
        printing = bits & 8 != 0
    }

    var description: String {
        let power = battery.map { "Battery \($0)%" } ?? "Battery unknown"
        let state = problems.isEmpty ? (printing ? "Printing" : "Ready") : problems.joined(separator: ", ")
        return "\(state) · \(power) · " + String(format: "0x%04X", bits)
    }
}

struct Decoder {
    private var buffer = [UInt8]()

    mutating func receive(_ data: Data) -> [Packet] {
        buffer += data
        var packets = [Packet]()
        while let start = buffer.firstIndex(of: 0x64) {
            buffer.removeFirst(start)
            guard buffer.count >= 5 else { return packets }
            let size = Int(buffer[3]) + 256 * Int(buffer[4])
            guard size <= 512 else { buffer.removeFirst(); continue }
            let end = size + 10
            guard buffer.count >= end else { return packets }
            let checksum = buffer[(end - 5)..<(end - 1)].reversed().reduce(UInt32(0)) { $0 << 8 | UInt32($1) }
            let expected = buffer.prefix(end - 5).reduce(UInt32(0x12345678 + 0x9b)) { $0 &+ UInt32($1) }
            guard buffer[end-1] == 0x9b, checksum == 0 || checksum == expected else {
                buffer.removeFirst()
                continue
            }
            packets.append(Packet(buffer[1], Array(buffer[5..<(5+size)])))
            buffer.removeFirst(end)
        }
        buffer.removeAll()
        return packets
    }
}
