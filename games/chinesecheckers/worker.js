(function (root) {
    'use strict'

    const id = 'chinesecheckers'
    const wasm = root.OfflineGames?.wasm || require('../../app/wasm.js')
    const limits = {
        easy:   {nodeBudget: 3_000,  maxDepth: 3, rootBand: 90, timeBudget: 200},
        medium: {nodeBudget: 24_000, maxDepth: 5, rootBand: 35, timeBudget: 500},
        hard:   {nodeBudget: 90_000, maxDepth: 8, rootBand: 10, timeBudget: 1_200},
    }
    const search = (board, side, difficulty, options) =>
        wasm.dispatch(id, {op: 'search', board, side, ...(limits[difficulty] || limits.medium), ...options})

    if (typeof module === 'object' && module.exports) {
        require('./api.js')
        module.exports = {search}
    } else {
        root.addEventListener('message', ({data}) => {
            if (data?.__offlineWasmModule) return
            const {board, side, difficulty, options} = data
            root.postMessage(search(board, side, difficulty, options))
        })
    }
})(globalThis)
