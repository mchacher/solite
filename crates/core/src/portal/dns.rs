//! The captive DNS (spec 101, R6): every name is the box, so that a phone's network check lands
//! on the setup page. A pure function: a query in, the answer out; the firmware owns the socket.

/// A DNS message over UDP is at most this many bytes (RFC 1035).
const MAX_PACKET: usize = 512;
/// The longest name on the wire, in bytes (RFC 1035).
const MAX_NAME: usize = 255;
const HEADER: usize = 12;

/// The answer to a standard query for one name, or `None` (no answer is sent) for anything else: a
/// response (QR set), an opcode other than 0, other than one question, a compressed or over-long
/// name, a packet over 512 bytes or cut short. An `A` query in class `IN` is answered with
/// `address` (TTL 0); any other type gets NOERROR with no record (so a phone asking `AAAA` falls
/// back to IPv4).
pub fn answer(query: &[u8], address: [u8; 4]) -> Option<Vec<u8>> {
    if query.len() < HEADER || query.len() > MAX_PACKET {
        return None;
    }
    let flags = u16::from_be_bytes([query[2], query[3]]);
    let opcode = (flags >> 11) & 0xF;
    if flags & 0x8000 != 0 || opcode != 0 {
        return None;
    }
    if u16::from_be_bytes([query[4], query[5]]) != 1 {
        return None;
    }
    // The question's name: labels of 1 to 63 bytes, no compression, ended by a zero.
    let mut end = HEADER;
    loop {
        let length = usize::from(*query.get(end)?);
        if length & 0xC0 != 0 {
            return None;
        }
        end += 1 + length;
        if end - HEADER > MAX_NAME {
            return None;
        }
        if length == 0 {
            break;
        }
    }
    let question_end = end.checked_add(4)?;
    let question = query.get(HEADER..question_end)?;
    let kind = u16::from_be_bytes([query[end], query[end + 1]]);
    let class = u16::from_be_bytes([query[end + 2], query[end + 3]]);
    let answers = u16::from(kind == 1 && class == 1);

    let mut reply = Vec::with_capacity(question_end + 16);
    reply.extend_from_slice(&query[..2]);
    // QR, authoritative, recursion available, the query's recursion-desired bit; NOERROR.
    let reply_flags = 0x8000 | 0x0400 | 0x0080 | (flags & 0x0100);
    reply.extend_from_slice(&reply_flags.to_be_bytes());
    reply.extend_from_slice(&1u16.to_be_bytes());
    reply.extend_from_slice(&answers.to_be_bytes());
    reply.extend_from_slice(&[0, 0, 0, 0]);
    reply.extend_from_slice(question);
    if answers == 1 {
        // The name is the question's (a pointer to offset 12), type A, class IN, TTL 0.
        reply.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 0, 0, 4]);
        reply.extend_from_slice(&address);
    }
    Some(reply)
}
