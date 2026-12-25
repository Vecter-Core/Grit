import random
import runpy
import zlib
from pathlib import Path

ref = runpy.run_path(str(Path(__file__).with_name('reference.py')))

def final_files(folder):
    return {p.name:p.read_bytes() for p in Path(folder).iterdir()}

def cases():
    rng = random.Random(211)
    samples = [b'', b'x', b'0'*10000, bytes(range(256)), b'abracadabra']
    for _ in range(82):
        k = rng.randrange(1,257)
        samples.append(bytes(rng.randrange(k) for _ in range(rng.randrange(3000))))
    tests = []
    for i,raw in enumerate(samples):
        data = ref['pack'](raw)
        broken = bytearray(data)
        broken[rng.randrange(len(data))] ^= 1
        tests.extend([
            (f'compress{i}',{'x':raw},[['c','x','y'],['d','y','z']]),
            (f'decode{i}',{'x':data},['d','x','y']),
            (f'flip{i}',{'x':broken},['d','x','y']),
            (f'cut{i}',{'x':data[:rng.randrange(len(data))]},['d','x','y'])])
    for i,(lens,payload) in enumerate([(b'\x01',b'\x01'),(b'\x01',b'\x80'),(b'\x01',b''),(b'\x02',b'\0'),(b'\x01'*3,b'\0'),(b'\xff',b'\0'),(b'\x01',b'\0\0')]):
        body = (1).to_bytes(4,'little')+lens.ljust(256,b'\0')+payload
        tests.append((f'invalid{i}',{'x':body+zlib.adler32(body).to_bytes(4,'little'),'y':b'keep'},['d','x','y']))
    return tests
