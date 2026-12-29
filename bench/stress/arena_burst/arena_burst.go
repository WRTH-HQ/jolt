package main

import (
	"fmt"
	"time"
)

type SpanRecord struct {
	start uint32
	len   uint32
	kind  uint32
	hash  uint32
}

func fillTokens(buf []uint32, seed uint32) uint32 {
	h := seed + 2166136261
	for i := range buf {
		h = (h ^ (uint32(i) + 1)) * 16777619
		buf[i] = h
	}
	return h
}

func fillSpans(spans []SpanRecord, tokens []uint32, seed uint32) uint64 {
	n := len(tokens)
	var acc uint64
	for i := range spans {
		t := tokens[i%n]
		h := (t ^ seed) * 2654435761
		rec := SpanRecord{
			start: uint32(i) * 4,
			len:   (t & 31) + 1,
			kind:  (seed + uint32(i)) & 7,
			hash:  h,
		}
		spans[i] = rec
		acc += uint64(rec.hash) + uint64(rec.len) + uint64(rec.kind)
	}
	return acc
}

func runBatch(b uint32) uint64 {
	n0 := int(64 + ((b * 13) & 63))
	n1 := int(64 + ((b * 29) & 63))
	n2 := int(64 + ((b * 43) & 63))
	n3 := int(64 + ((b * 59) & 63))

	m0 := int(16 + ((b * 7) & 31))
	m1 := int(16 + ((b * 11) & 31))
	m2 := int(16 + ((b * 17) & 31))
	m3 := int(16 + ((b * 23) & 31))

	t0 := make([]uint32, n0)
	t1 := make([]uint32, n1)
	t2 := make([]uint32, n2)
	t3 := make([]uint32, n3)

	r0 := make([]SpanRecord, m0)
	r1 := make([]SpanRecord, m1)
	r2 := make([]SpanRecord, m2)
	r3 := make([]SpanRecord, m3)

	var acc uint64
	acc += uint64(fillTokens(t0, b+1))
	acc += uint64(fillTokens(t1, b+2))
	acc += uint64(fillTokens(t2, b+3))
	acc += uint64(fillTokens(t3, b+4))

	acc += fillSpans(r0, t0, b+11)
	acc += fillSpans(r1, t1, b+22)
	acc += fillSpans(r2, t2, b+33)
	acc += fillSpans(r3, t3, b+44)
	return acc
}

func benchStressArenaBurst() {
	const batches uint32 = 50000
	const totalOps uint64 = uint64(batches) * 8
	var checksum uint64

	t0 := time.Now()
	for b := uint32(0); b < batches; b++ {
		digest := runBatch(b)
		checksum = (checksum + digest) % 1000000007
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6

	errors := 0
	if checksum != 471172686 {
		errors = 1
	}
	opsSec := 0.0
	if elapsedMs > 0 {
		opsSec = float64(totalOps) * 1000.0 / elapsedMs
	}
	fmt.Printf(`{"bench":"stress_arena_burst","ops":%d,"errors":%d,"elapsed_ms":%.2f,"ops_per_sec":%.2f,"checksum":%d}`+"\n",
		totalOps, errors, elapsedMs, opsSec, checksum)
}

func main() {
	benchStressArenaBurst()
}
