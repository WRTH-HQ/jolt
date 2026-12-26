package main

import (
	"fmt"
	"sync"
	"time"
)

func benchStressPipeline() {
	const nProducers = 16
	const perProducer uint64 = 10000
	const totalMsgs = nProducers * int(perProducer)
	const expectedSum uint64 = 38638828736

	ch1 := make(chan uint64, 64)
	ch2 := make(chan uint64, 64)
	ch3 := make(chan uint64, 32)

	t0 := time.Now()
	var wg1, wg2, wg3 sync.WaitGroup
	for p := 0; p < nProducers; p++ {
		wg1.Add(1)
		go func(pid uint64) {
			defer wg1.Done()
			start := pid*perProducer + 1
			for i := uint64(0); i < perProducer; i++ {
				ch1 <- start + i
			}
		}(uint64(p))
	}
	go func() {
		wg1.Wait()
		close(ch1)
	}()

	for w := 0; w < 8; w++ {
		wg2.Add(1)
		go func() {
			defer wg2.Done()
			for v := range ch1 {
				ch2 <- (v*3 + 7) ^ (v >> 2)
			}
		}()
	}
	go func() {
		wg2.Wait()
		close(ch2)
	}()

	for a := 0; a < 4; a++ {
		wg3.Add(1)
		go func() {
			defer wg3.Done()
			var acc uint64
			cnt := 0
			for v := range ch2 {
				acc += v
				cnt++
				if cnt == 10 {
					ch3 <- acc
					acc = 0
					cnt = 0
				}
			}
			if cnt > 0 {
				ch3 <- acc
			}
		}()
	}
	go func() {
		wg3.Wait()
		close(ch3)
	}()

	var totalSum uint64
	batches := 0
	for b := range ch3 {
		totalSum += b
		batches++
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	errors := 0
	if totalSum != expectedSum || batches < 16000 {
		errors = 1
	}
	fmt.Printf(`{"bench":"stress_pipeline","ops":%d,"errors":%d,"elapsed_ms":%.2f,"ops_per_sec":%.2f,"batches":%d,"sum":%d}`+"\n",
		totalMsgs, errors, elapsedMs, float64(totalMsgs)*1000.0/elapsedMs, batches, totalSum)
}


func main() {
	benchStressPipeline()
}
