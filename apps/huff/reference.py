import heapq
import struct
import sys
import zlib
from collections import Counter
from pathlib import Path

def codes(lengths):
    entries = sorted((n,s) for s,n in enumerate(lengths) if n)
    if entries and entries[-1][0]>40:
        raise ValueError
    code = prev = 0
    table = {}
    for n,s in entries:
        code <<= n-prev
        table[s] = format(code,f'0{n}b')
        code += 1
        prev = n
    if len(entries)==1:
        if prev!=1:
            raise ValueError
    elif entries and code!=1<<prev:
        raise ValueError
    return table

def pack(raw):
    if len(raw)>2**24:
        raise ValueError
    heap = [(f,x,[x]) for x,f in Counter(raw).items()]
    heapq.heapify(heap)
    lengths = bytearray(256)
    if len(heap)==1:
        lengths[heap[0][1]]=1
    serial = 256
    while len(heap)>1:
        a,_,left = heapq.heappop(heap)
        b,_,right = heapq.heappop(heap)
        group = left+right
        for x in group:
            lengths[x]+=1
        heapq.heappush(heap,(a+b,serial,group))
        serial+=1
    table = codes(lengths)
    body = bytearray(struct.pack('<I',len(raw)))+lengths
    bits = ''
    for x in raw:
        bits += table[x]
        while len(bits)>=8:
            body.append(int(bits[:8],2))
            bits = bits[8:]
    if bits:
        body.append(int(bits.ljust(8,'0'),2))
    return bytes(body)+struct.pack('<I',zlib.adler32(body))

def unpack(data):
    if len(data)<264 or struct.pack('<I',zlib.adler32(data[:-4]))!=data[-4:]:
        raise ValueError
    n, = struct.unpack_from('<I',data)
    table = {bits:x for x,bits in codes(data[4:260]).items()}
    if n>2**24 or bool(n)!=bool(table):
        raise ValueError
    raw = bytearray()
    prefix = ''
    for i,x in enumerate(data[260:-4]):
        for j,bit in enumerate(f'{x:08b}'):
            prefix += bit
            if len(prefix)>40:
                raise ValueError
            if prefix in table:
                raw.append(table[prefix])
                prefix = ''
                if len(raw)==n:
                    if i!=len(data)-265 or x%(1<<(7-j)):
                        raise ValueError
                    return raw
    if n or len(data)!=264:
        raise ValueError
    return raw

if __name__=='__main__':
    try:
        _,op,src,dst = sys.argv
        Path(dst).write_bytes({'c':pack,'d':unpack}[op](Path(src).read_bytes()))
    except (OSError,KeyError,ValueError):
        sys.exit(2)
